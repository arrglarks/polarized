//! A feed of kills without zKillboard.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use polarized_core::{Kill, Timestamp};
use polarized_runtime::kill_feed::{FeedState, KillFeed, Polled, ReadKill, Start};
use polarized_runtime::{BoxFuture, Installation, KillReader};

pub fn timestamp(at: SystemTime) -> Timestamp {
    Timestamp(at.duration_since(UNIX_EPOCH).unwrap().as_millis() as i64)
}

/// A feed that hands out what a test puts in it, one kill a poll.
#[derive(Clone, Default)]
pub struct ScriptedFeed(Arc<Mutex<Script>>);

#[derive(Default)]
struct Script {
    reading: bool,
    starts: Vec<Start>,
    next: u64,
    files: VecDeque<ReadKill>,
}

impl ScriptedFeed {
    /// Publishes `kill`, uploaded at `uploaded_at`.
    pub fn publish(&self, kill: Kill, uploaded_at: SystemTime) {
        let mut script = self.0.lock().unwrap();
        script.next += 1;
        let number = script.next;
        script.files.push_back(ReadKill {
            number,
            kill,
            uploaded_at: timestamp(uploaded_at),
        });
    }

    /// Has `reader` read everything published for `installation`, as at `at`.
    pub async fn read_all(&self, reader: &KillReader, installation: &Installation, at: SystemTime) {
        loop {
            reader.step(installation, at).await;
            if self.0.lock().unwrap().files.is_empty() {
                break;
            }
        }
    }

    /// Where it was told to start reading, each time.
    pub fn starts(&self) -> Vec<Start> {
        self.0.lock().unwrap().starts.clone()
    }
}

impl KillFeed for ScriptedFeed {
    fn start(&self, from: Start) {
        let mut script = self.0.lock().unwrap();
        script.reading = true;
        script.starts.push(from);
    }

    fn stop(&self) {
        self.0.lock().unwrap().reading = false;
    }

    fn poll(&self, _: SystemTime) -> BoxFuture<'_, Polled> {
        let mut script = self.0.lock().unwrap();
        let polled = match script.reading {
            true => script
                .files
                .pop_front()
                .map_or(Polled::NoFile, Polled::Read),
            false => Polled::NotDue,
        };
        Box::pin(async { polled })
    }

    fn due(&self) -> Option<SystemTime> {
        self.0.lock().unwrap().reading.then_some(UNIX_EPOCH)
    }

    fn state(&self) -> FeedState {
        match self.0.lock().unwrap().reading {
            true => FeedState::Reading,
            false => FeedState::Stopped,
        }
    }
}
