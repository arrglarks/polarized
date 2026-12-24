//! A feed of kills without zKillboard.

use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{SystemTime, UNIX_EPOCH};

use polarized_core::{Kill, Timestamp};
use polarized_runtime::kill_feed::{Failure, FeedState, KillFeed, Polled, ReadKill, Start};
use polarized_runtime::{BoxFuture, Installation, KillReader};
use tokio::sync::oneshot;

pub fn timestamp(at: SystemTime) -> Timestamp {
    Timestamp(at.duration_since(UNIX_EPOCH).unwrap().as_millis() as i64)
}

/// A feed that hands out what a test puts in it, one kill a poll. Its
/// numbers start at 1, and it takes every file for a recent one.
#[derive(Clone, Default)]
pub struct ScriptedFeed(Arc<Mutex<Script>>);

#[derive(Default)]
struct Script {
    files: Vec<ReadKill>,
    starts: Vec<Start>,
    reading: Option<Next>,
    /// Whether every request fails.
    fails: bool,
    /// Holds the next answer back until told.
    held: Option<oneshot::Receiver<()>>,
}

#[derive(Clone, Copy)]
enum Next {
    /// Read this number's file.
    Read(u64),
    /// See whether this number has one, and read on after it.
    Check(u64),
}

impl Script {
    fn file(&self, number: u64) -> Option<ReadKill> {
        let index = usize::try_from(number.checked_sub(1)?).ok()?;
        self.files.get(index).cloned()
    }

    fn poll(&mut self) -> Polled {
        if self.fails && self.reading.is_some() {
            return Polled::Failed(Failure::TimedOut);
        }
        let (next, polled) = match self.reading {
            None => (None, Polled::NotDue),
            Some(Next::Read(number)) => match self.file(number) {
                Some(file) => (Some(Next::Read(number + 1)), Polled::Read(file)),
                None => (Some(Next::Read(number)), Polled::NoFile),
            },
            Some(Next::Check(number)) => match self.file(number) {
                Some(_) => (Some(Next::Read(number + 1)), Polled::Searching),
                None => (None, Polled::Missing { number }),
            },
        };
        self.reading = next;
        polled
    }
}

impl ScriptedFeed {
    /// Publishes `kill`, uploaded at `uploaded_at`.
    pub fn publish(&self, kill: Kill, uploaded_at: SystemTime) {
        let mut script = self.lock();
        let number = script.files.len() as u64 + 1;
        script.files.push(ReadKill {
            number,
            kill,
            uploaded_at: timestamp(uploaded_at),
        });
    }

    /// Has `reader` read everything published for `installation`, as at `at`.
    /// It must have a map to read for.
    pub async fn read_all(&self, reader: &KillReader, installation: &Installation, at: SystemTime) {
        let newest = self.lock().files.len() as u64;
        // Some to find where to start, and one for each file.
        for _ in 0..newest + 5 {
            reader.step(installation, at).await;
            if matches!(self.lock().reading, Some(Next::Read(number)) if number > newest) {
                return;
            }
        }
        panic!("it doesn't read: {:?}", self.starts());
    }

    /// Makes every request from now on fail, or none.
    pub fn fail(&self, fails: bool) {
        self.lock().fails = fails;
    }

    /// Holds the answer to the next request back until the sender this gives
    /// is used or dropped. What it says stays as it was when asked.
    pub fn hold(&self) -> oneshot::Sender<()> {
        let (release, held) = oneshot::channel();
        self.lock().held = Some(held);
        release
    }

    /// Where it was told to start reading, each time.
    pub fn starts(&self) -> Vec<Start> {
        self.lock().starts.clone()
    }

    fn lock(&self) -> MutexGuard<'_, Script> {
        self.0.lock().unwrap()
    }
}

impl KillFeed for ScriptedFeed {
    fn start(&self, from: Start) {
        let mut script = self.lock();
        script.starts.push(from);
        script.reading = Some(match from {
            Start::Recent => Next::Read(1),
            Start::At(number) => Next::Read(number),
            Start::After(number) => Next::Check(number),
        });
    }

    fn stop(&self) {
        self.lock().reading = None;
    }

    fn poll(&self, _: SystemTime) -> BoxFuture<'_, Polled> {
        let mut script = self.lock();
        let (polled, held) = (script.poll(), script.held.take());
        Box::pin(async {
            if let Some(held) = held {
                let _ = held.await;
            }
            polled
        })
    }

    fn due(&self) -> Option<SystemTime> {
        self.lock().reading.map(|_| UNIX_EPOCH)
    }

    fn state(&self) -> FeedState {
        let script = self.lock();
        match script.reading {
            Some(_) if script.fails => FeedState::Failing {
                failure: Failure::TimedOut,
                retry_at: UNIX_EPOCH,
            },
            Some(_) => FeedState::Reading,
            None => FeedState::Stopped,
        }
    }
}
