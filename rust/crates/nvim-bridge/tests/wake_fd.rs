//! Its own test binary: it restores the default SIGPIPE action process-wide.

use std::io::Read;
use std::os::fd::FromRawFd;
use std::time::{Duration, Instant};

use nvim_bridge::Bridge;

/// libuv closes the fd it was handed while nvim exits; a worker finishing a job
/// after that must not hit a pipe without readers, whose SIGPIPE kills nvim.
#[test]
fn closing_a_handed_out_wake_fd_keeps_the_pipe_open() {
    // Rust ignores SIGPIPE by default; nvim does not.
    unsafe { libc::signal(libc::SIGPIPE, libc::SIG_DFL) };
    let b = Bridge::new(1).unwrap();
    assert_eq!(unsafe { libc::close(b.wake_fd()) }, 0);

    b.spawn(None, |_| Ok(1));
    let deadline = Instant::now() + Duration::from_secs(2);
    let mut done = Vec::new();
    while done.is_empty() && Instant::now() < deadline {
        done.extend(b.drain());
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(done.len(), 1, "the worker survived its wake write");

    // A later handle still receives the wake byte.
    let mut f = unsafe { std::fs::File::from_raw_fd(b.wake_fd()) };
    let mut buf = [0u8; 8];
    assert!(f.read(&mut buf).unwrap() >= 1);
}
