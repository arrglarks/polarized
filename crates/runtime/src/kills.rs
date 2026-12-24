//! Recent kills (spec #382 §3, ADR 0019), in memory only.
//!
//! There are two kinds of collection:
//!
//! - the installation's own ([`OwnKills`]): what it read from zKillboard
//!   itself. It goes to every map, and to maps created or joined later
//!   (§12.4);
//! - each map's ([`Kills`], from [`Member::kills`](crate::Member::kills)):
//!   what the map shows, and all its peers may ever be sent.
//!
//! Kills only ever go from the first to the second, and the types keep it
//! so. A map's kills never reach another map, or the installation's own:
//! someone in two maps could then tell that two members are the same
//! installation (ADR 0003).

use std::collections::{BTreeMap, HashMap};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, SystemTime};

use polarized_core::{Kill, KillmailId, RECENT_KILL, Timestamp};

use crate::Installation;
use crate::kill_feed::{FeedState, KillFeed, Polled, Start};

/// How many kills a map holds at most: the newest.
pub const MAX_KILLS: usize = 5000;

/// Kills, each once, by the killmail ID, the newest at most [`MAX_KILLS`].
#[derive(Debug, Clone, Default)]
pub struct Kills {
    by_time: BTreeMap<(Timestamp, KillmailId), Kill>,
    times: HashMap<KillmailId, Timestamp>,
}

impl Kills {
    /// Every kill, the latest first.
    pub fn iter(&self) -> impl Iterator<Item = &Kill> {
        self.by_time.values().rev()
    }

    /// Puts in `kill`, which this installation read itself: that beats any
    /// other copy of it. Says whether anything changed.
    pub(crate) fn put_read(&mut self, kill: Kill) -> bool {
        if let Some(held) = self.times.get(&kill.id) {
            let held = (*held, kill.id);
            if self.by_time.get(&held) == Some(&kill) {
                return false;
            }
            self.by_time.remove(&held);
        }
        self.times.insert(kill.id, kill.killed_at);
        self.by_time.insert((kill.killed_at, kill.id), kill);
        if self.by_time.len() <= MAX_KILLS {
            return true;
        }
        let ((_, oldest), _) = self.by_time.pop_first().expect("it is full");
        self.times.remove(&oldest);
        oldest != kill.id
    }

    /// Puts in all of `own`. Says whether anything changed.
    pub(crate) fn put_all_read(&mut self, own: &OwnKills) -> bool {
        let mut changed = false;
        for kill in own.0.iter() {
            changed |= self.put_read(*kill);
        }
        changed
    }

    /// Drops the kills that aren't recent at `at`. Says whether there were
    /// any.
    pub(crate) fn age_out(&mut self, at: Timestamp) -> bool {
        let before = self.by_time.len();
        while let Some(oldest) = self.by_time.first_entry() {
            if oldest.get().is_recent_at(at) {
                break;
            }
            self.times.remove(&oldest.remove().id);
        }
        self.by_time.len() != before
    }
}

/// What the installation read from zKillboard itself, the newest at most
/// [`MAX_KILLS`]. Nothing heard in a map goes in.
#[derive(Debug, Default)]
pub(crate) struct OwnKills(Kills);

impl OwnKills {
    /// Puts in `kill`, just read. Says whether that is news for the maps.
    pub(crate) fn put_read(&mut self, kill: Kill) -> bool {
        self.0.put_read(kill)
    }

    /// Drops the kills that aren't recent at `at`.
    pub(crate) fn age_out(&mut self, at: Timestamp) {
        self.0.age_out(at);
    }
}

/// Decides when the installation reads zKillboard's feed (ADR 0020), and
/// hands its maps what it reads.
///
/// The app and the always-on member each have one, and call
/// [`step`](Self::step) whenever [`wait`](Self::wait) has passed:
///
/// ```no_run
/// # async fn demo(reader: polarized_runtime::KillReader, installation: polarized_runtime::Installation) {
/// use std::time::SystemTime;
/// loop {
///     reader.step(&installation, SystemTime::now()).await;
///     tokio::time::sleep(reader.wait(SystemTime::now())).await;
/// }
/// # }
/// ```
///
/// An installation without one reads nothing.
pub struct KillReader {
    feed: Box<dyn KillFeed>,
    reached: Mutex<Option<Reached>>,
}

/// How far the installation has read.
#[derive(Debug, Clone, Copy)]
struct Reached {
    /// The highest number read.
    number: u64,
    /// When reading was last there.
    at: SystemTime,
}

impl KillReader {
    /// It reads nothing until the first [`step`](Self::step).
    pub fn new(feed: impl KillFeed + 'static) -> Self {
        Self {
            feed: Box::new(feed),
            reached: Mutex::default(),
        }
    }

    /// Starts or stops reading for `installation`'s maps as at `at`, the
    /// time now, and makes the next request if one is due: one at most.
    /// With no maps, nothing is read.
    pub async fn step(&self, installation: &Installation, at: SystemTime) {
        let wanted = !installation.members().is_empty();
        let reading = self.feed.due().is_some();
        if wanted && !reading {
            self.feed.start(self.resume_from(at));
        } else if reading && !wanted {
            self.feed.stop();
        }
        match self.feed.poll(at).await {
            Polled::Read(read) => {
                if read.is_recent() {
                    installation.keep_read(read.kill);
                }
                self.reached(read.number, at);
            }
            Polled::Skipped { number } => self.reached(number, at),
            Polled::NoFile => {
                if let Some(reached) = &mut *self.lock() {
                    reached.at = at;
                }
            }
            Polled::NotDue | Polled::Searching | Polled::Failed(_) => {}
        }
    }

    /// How long after `at` the next [`step`](Self::step) can do something:
    /// at most a second, since the maps may change meanwhile.
    pub fn wait(&self, at: SystemTime) -> Duration {
        const LONGEST: Duration = Duration::from_secs(1);
        self.feed.due().map_or(LONGEST, |due| {
            due.duration_since(at).unwrap_or_default().min(LONGEST)
        })
    }

    /// How this installation's own reading is going.
    pub fn state(&self) -> FeedState {
        self.feed.state()
    }

    /// Where reading starts at `at`: with the number after the last one
    /// read, or with the recent kills if that was longer ago than a kill is
    /// recent. The next number's file may be gone by then.
    fn resume_from(&self, at: SystemTime) -> Start {
        match *self.lock() {
            Some(reached)
                if at
                    .duration_since(reached.at)
                    .is_ok_and(|since| since <= RECENT_KILL) =>
            {
                Start::At(reached.number + 1)
            }
            _ => Start::Recent,
        }
    }

    fn reached(&self, number: u64, at: SystemTime) {
        *self.lock() = Some(Reached { number, at });
    }

    fn lock(&self) -> MutexGuard<'_, Option<Reached>> {
        self.reached.lock().unwrap_or_else(|e| e.into_inner())
    }
}
