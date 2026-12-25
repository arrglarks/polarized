//! Work that may never end.

use std::io;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::thread;
use std::time::{Duration, Instant};

/// How long a read may take before it counts as one that doesn't return
/// (R10). It holds up everything else only for this long, and only once.
/// Generous, so that a busy computer isn't trouble.
const PATIENCE: Duration = Duration::from_secs(5);

/// Does one piece of work at a time on a thread of its own, so that a read
/// that never returns doesn't stop anything else (R1). Such a thread is left
/// behind: nothing waits for it, not even at shutdown.
#[derive(Debug)]
pub(super) struct Worker<T> {
    /// When its work started, and where the result comes.
    running: Option<(Instant, Receiver<io::Result<T>>)>,
}

impl<T> Default for Worker<T> {
    fn default() -> Self {
        Self { running: None }
    }
}

impl<T: Send + 'static> Worker<T> {
    /// Whether it has work whose result hasn't been taken yet.
    pub(super) fn is_running(&self) -> bool {
        self.running.is_some()
    }

    /// Starts `work`. What is still running is given up on.
    pub(super) fn start(&mut self, work: impl FnOnce() -> io::Result<T> + Send + 'static) {
        let (done, result) = mpsc::channel();
        thread::spawn(move || {
            // Nobody is there to receive it if it was given up on.
            let _ = done.send(work());
        });
        self.running = Some((Instant::now(), result));
    }

    /// Takes the result, waiting for it until [`PATIENCE`] after the start:
    /// not at all if it is late already. `None` if it isn't there by then,
    /// or if nothing is running. An error too if the work panicked.
    pub(super) fn take(&mut self) -> Option<io::Result<T>> {
        let (started, result) = self.running.as_ref()?;
        let left = PATIENCE.saturating_sub(started.elapsed());
        let result = match result.recv_timeout(left) {
            Err(RecvTimeoutError::Timeout) => return None,
            Err(RecvTimeoutError::Disconnected) => Err(io::Error::other("the work panicked")),
            Ok(result) => result,
        };
        self.running = None;
        Some(result)
    }
}
