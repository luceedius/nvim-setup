//! Background job pool for Neovim plugins. Workers run jobs off the UI
//! thread, queue completions, and write a byte to a pipe so the Lua side can
//! wake up via libuv and call `drain`.

use std::collections::HashMap;
use std::io::Write;
use std::os::fd::AsRawFd;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use crossbeam_channel::Sender;

#[cfg(feature = "lua")]
mod lua;
#[cfg(feature = "lua")]
pub use lua::export;

pub type JobId = u64;

/// Cooperative cancellation flag; set when a newer job with the same key is spawned.
#[derive(Clone)]
pub struct CancelToken(Arc<AtomicBool>);

impl CancelToken {
    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }
}

pub struct Completion {
    pub id: JobId,
    pub result: Result<Box<dyn erased_serde::Serialize + Send>, String>,
}

type Job = Box<dyn FnOnce() + Send>;

struct Shared {
    done: Mutex<Vec<Completion>>,
    /// Jobs whose result was dropped because a newer job took their key.
    cancelled: Mutex<Vec<JobId>>,
    keyed: Mutex<HashMap<String, (JobId, Arc<AtomicBool>)>>,
    wake_tx: Mutex<os_pipe::PipeWriter>,
}

pub struct Bridge {
    shared: Arc<Shared>,
    jobs: Sender<Job>,
    wake_rx: os_pipe::PipeReader,
    next_id: AtomicU64,
}

fn set_nonblocking(fd: i32) -> std::io::Result<()> {
    unsafe {
        let flags = libc::fcntl(fd, libc::F_GETFL);
        if flags < 0 || libc::fcntl(fd, libc::F_SETFL, flags | libc::O_NONBLOCK) < 0 {
            return Err(std::io::Error::last_os_error());
        }
    }
    Ok(())
}

impl Bridge {
    pub fn new(threads: usize) -> std::io::Result<Arc<Bridge>> {
        let (wake_rx, wake_tx) = os_pipe::pipe()?;
        // Reader is polled from libuv; a non-blocking writer keeps workers from
        // stalling if the UI never drains the pipe.
        set_nonblocking(wake_rx.as_raw_fd())?;
        set_nonblocking(wake_tx.as_raw_fd())?;

        let shared = Arc::new(Shared {
            done: Mutex::new(Vec::new()),
            cancelled: Mutex::new(Vec::new()),
            keyed: Mutex::new(HashMap::new()),
            wake_tx: Mutex::new(wake_tx),
        });
        let (jobs, rx) = crossbeam_channel::unbounded::<Job>();
        for _ in 0..threads.max(1) {
            let rx = rx.clone();
            std::thread::Builder::new()
                .name("nvim-bridge".into())
                .spawn(move || {
                    while let Ok(job) = rx.recv() {
                        job();
                    }
                })?;
        }
        Ok(Arc::new(Bridge { shared, jobs, wake_rx, next_id: AtomicU64::new(1) }))
    }

    /// A new descriptor for the wake pipe's read end, owned by the caller. The
    /// bridge keeps its own, so the pipe always has a reader: closing the
    /// returned fd (libuv does at exit) can't make a worker's write raise SIGPIPE.
    pub fn wake_fd(&self) -> i32 {
        // Close-on-exec like the original, so spawned git processes don't inherit it.
        unsafe { libc::fcntl(self.wake_rx.as_raw_fd(), libc::F_DUPFD_CLOEXEC, 0) }
    }

    /// Runs `f` on the pool. A job spawned with a key cancels the previous job
    /// under that key, and a cancelled job's completion is discarded.
    pub fn spawn<T, F>(&self, key: Option<String>, f: F) -> JobId
    where
        T: serde::Serialize + Send + 'static,
        F: FnOnce(&CancelToken) -> Result<T, String> + Send + 'static,
    {
        let id = self.next_id.fetch_add(1, Ordering::SeqCst);
        let flag = Arc::new(AtomicBool::new(false));
        if let Some(k) = &key {
            let prev = self.shared.keyed.lock().unwrap().insert(k.clone(), (id, flag.clone()));
            if let Some((_, old)) = prev {
                old.store(true, Ordering::SeqCst);
            }
        }

        let shared = self.shared.clone();
        let token = CancelToken(flag.clone());
        let job: Job = Box::new(move || {
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| f(&token)))
                .unwrap_or_else(|_| Err("job panicked".to_string()));

            if let Some(k) = &key {
                let mut keyed = shared.keyed.lock().unwrap();
                if keyed.get(k).is_some_and(|(cur, _)| *cur == id) {
                    keyed.remove(k);
                }
            }
            if token.is_cancelled() {
                shared.cancelled.lock().unwrap().push(id);
                // Woken too: the superseding job may already have finished and been drained.
                let _ = shared.wake_tx.lock().unwrap().write(&[1]);
                return;
            }
            let result = result.map(|v| Box::new(v) as Box<dyn erased_serde::Serialize + Send>);
            shared.done.lock().unwrap().push(Completion { id, result });
            // WouldBlock means the pipe already holds unread wake bytes.
            let _ = shared.wake_tx.lock().unwrap().write(&[1]);
        });
        self.jobs.send(job).expect("workers outlive the bridge");
        id
    }

    pub fn drain(&self) -> Vec<Completion> {
        std::mem::take(&mut *self.shared.done.lock().unwrap())
    }

    /// Ids of superseded keyed jobs that finished since the last call; they
    /// never produce a completion.
    pub fn drain_cancelled(&self) -> Vec<JobId> {
        std::mem::take(&mut *self.shared.cancelled.lock().unwrap())
    }
}
