//! Reading the characters' Local chat logs, in a loop of its own (R1 of
//! #541): nothing here waits for ESI, or for a lock held while waiting for
//! it.

use super::*;

use polarized_eve_logs::{Arrival, Input, LineKind, LogNews, Place};

/// How often [`Shell::start_reading_logs`] reads the logs. At most 500 ms, so
/// that a jump is on the map within about a second (R2 of #541).
pub const LOG_TICK: Duration = Duration::from_millis(500);

impl<S: Sink> Shell<S> {
    /// Reads what is new in the Local chat log of every character and
    /// auto-maps their jumps, as if it were `at`, for tests that step
    /// through time. [`start_reading_logs`](Self::start_reading_logs) does
    /// this every [`LOG_TICK`].
    pub async fn read_logs_at(&self, at: SystemTime) {
        self.shared.read_logs(at).await
    }

    /// Reads the logs every [`LOG_TICK`] until shutdown.
    pub fn start_reading_logs(&self) {
        let shared = self.shared.clone();
        self.tasks().push(tokio::spawn(async move {
            loop {
                shared.read_logs(SystemTime::now()).await;
                tokio::time::sleep(LOG_TICK).await;
            }
        }));
    }
}

impl<S: Sink> Shared<S> {
    /// Tells the characters' jump sources what is new in their logs, and that
    /// time has passed.
    async fn read_logs(&self, at: SystemTime) {
        let mut reader = self.log_reader.clone().lock_owned().await;
        let characters: Vec<u64> = self.characters.list().iter().map(|c| c.id).collect();
        // Files are read on a thread that nothing else waits for. The reader
        // leaves a read that never returns behind, so this ends.
        let read = tokio::task::spawn_blocking(move || {
            let news = reader.read(&characters, at);
            (reader, news)
        });
        // It fails only if the reader panicked, or at shutdown.
        let Ok((_reader, news)) = read.await else {
            return;
        };
        if !news.is_empty() {
            let told = news.iter().map(|&(id, news)| (id, Input::Log(news)));
            self.tell(told, false, at).await;
        }
        for (id, news) in &news {
            if let Some(system) = names_system_now(news) {
                self.poller.ask_soon(*id, system.0, at);
            }
        }
        // Whatever was read, or wasn't: time passes for every character.
        self.tick_jump_sources(at).await;
    }
}

/// The system a new line of a log puts its character in, for ESI to be asked
/// about (E2 of #541).
fn names_system_now(news: &LogNews) -> Option<SystemId> {
    match news {
        LogNews::Arrived(Arrival {
            place: Place::System(system),
            kind: LineKind::StartsFile | LineKind::Next,
            ..
        }) => Some(*system),
        _ => None,
    }
}
