use std::io::Read;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use nvim_bridge::{Bridge, Completion};

fn wait_drain(b: &Bridge, n: usize) -> Vec<Completion> {
    let deadline = Instant::now() + Duration::from_secs(2);
    let mut out = Vec::new();
    while out.len() < n && Instant::now() < deadline {
        out.extend(b.drain());
        std::thread::sleep(Duration::from_millis(5));
    }
    out
}

fn value(c: &Completion) -> serde_json::Value {
    match &c.result {
        Ok(v) => serde_json::to_value(v).unwrap(),
        Err(e) => panic!("unexpected error {e}"),
    }
}

#[test]
fn spawn_delivers_result_and_writes_wake_byte() {
    let b = Bridge::new(2).unwrap();
    b.spawn(None, |_| Ok(42));

    // The fd is non-blocking: poll until the byte shows up.
    let mut f = unsafe { <std::fs::File as std::os::fd::FromRawFd>::from_raw_fd(b.wake_fd()) };
    let deadline = Instant::now() + Duration::from_secs(2);
    let mut buf = [0u8; 8];
    let mut got = 0;
    while got == 0 && Instant::now() < deadline {
        match f.read(&mut buf) {
            Ok(n) => got = n,
            Err(_) => std::thread::sleep(Duration::from_millis(5)),
        }
    }
    assert!(got >= 1, "no wake byte");

    let done = wait_drain(&b, 1);
    assert_eq!(done.len(), 1);
    assert_eq!(value(&done[0]), serde_json::json!(42));
}

#[test]
fn errors_are_delivered() {
    let b = Bridge::new(1).unwrap();
    b.spawn(None, |_| Err::<(), _>("boom".to_string()));
    let done = wait_drain(&b, 1);
    assert_eq!(done.len(), 1);
    assert_eq!(done[0].result.as_ref().err(), Some(&"boom".to_string()));
}

#[test]
fn keyed_spawn_drops_superseded_result() {
    let b = Bridge::new(2).unwrap();
    let saw_cancel = Arc::new(AtomicBool::new(false));
    let flag = saw_cancel.clone();
    b.spawn(Some("k".into()), move |tok| {
        std::thread::sleep(Duration::from_millis(100));
        flag.store(tok.is_cancelled(), Ordering::SeqCst);
        Ok(1)
    });
    let second = b.spawn(Some("k".into()), |_| Ok(2));

    std::thread::sleep(Duration::from_millis(300));
    let done = b.drain();
    assert_eq!(done.len(), 1);
    assert_eq!(done[0].id, second);
    assert_eq!(value(&done[0]), serde_json::json!(2));
    assert!(saw_cancel.load(Ordering::SeqCst));
}

#[test]
fn drain_cancelled_reports_superseded_jobs_once() {
    let b = Bridge::new(2).unwrap();
    let first = b.spawn(Some("k".into()), |_| {
        std::thread::sleep(Duration::from_millis(100));
        Ok(1)
    });
    let second = b.spawn(Some("k".into()), |_| Ok(2));
    let unkeyed = b.spawn(None, |_| Ok(3));

    std::thread::sleep(Duration::from_millis(300));
    let mut done: Vec<_> = b.drain().iter().map(|c| c.id).collect();
    done.sort();
    assert_eq!(done, vec![second, unkeyed]);
    assert_eq!(b.drain_cancelled(), vec![first]);
    assert!(b.drain_cancelled().is_empty());
}

#[test]
fn unkeyed_jobs_run_in_parallel() {
    let b = Bridge::new(4).unwrap();
    let start = Instant::now();
    for _ in 0..4 {
        b.spawn(None, |_| {
            std::thread::sleep(Duration::from_millis(200));
            Ok(())
        });
    }
    let done = wait_drain(&b, 4);
    assert_eq!(done.len(), 4);
    assert!(start.elapsed() < Duration::from_millis(600));
}

#[test]
fn wake_fd_is_close_on_exec() {
    let b = Bridge::new(1).unwrap();
    let fd = b.wake_fd();
    // git and other children spawned by nvim must not inherit the pipe.
    let flags = unsafe { libc::fcntl(fd, libc::F_GETFD) };
    unsafe { libc::close(fd) };
    assert!(flags >= 0 && flags & libc::FD_CLOEXEC != 0, "flags {flags}");
}
