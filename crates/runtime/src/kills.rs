//! Recent kills (spec #382 §3, ADR 0019), in memory only.
//!
//! There are two kinds of collection:
//!
//! - the installation's own ([`OwnKills`]): what it read from zKillboard
//!   itself. It goes to every map, and to maps created or joined later
//!   (§12.4);
//! - each map's ([`Kills`], from [`Member::kills`](crate::Member::kills)):
//!   the installation's own and those heard from the map's other members. It
//!   is what the map shows, and all its peers may ever be sent.
//!
//! Each also knows how far zKillboard's feed has been read, by its numbers
//! (ADR 0020).
//!
//! Kills only ever go from the first to the second, and the types keep it
//! so. A map's kills never reach another map, or the installation's own:
//! someone in two maps could then tell that two members are the same
//! installation (ADR 0003).

use std::collections::{BTreeMap, HashMap};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, SystemTime};

use polarized_core::{Kill, KillmailId, RECENT_KILL, Timestamp};
use polarized_net::KillNews;

use crate::Installation;
use crate::kill_feed::{FeedState, KillFeed, Polled, Start};

/// How many kills a map holds at most: the newest.
pub const MAX_KILLS: usize = 5000;
/// How far in the future a kill heard from a member may be, as this clock
/// may be slow. Later ones are made up, and dropped (§12.2).
pub const MAX_KILL_AHEAD: Duration = Duration::from_secs(5 * 60);

/// Kills, each once, by the killmail ID, the newest at most [`MAX_KILLS`],
/// and how far the feed they came from has been read.
#[derive(Debug, Clone, Default)]
pub struct Kills {
    by_time: BTreeMap<(Timestamp, KillmailId), Kill>,
    times: HashMap<KillmailId, Timestamp>,
    /// The highest number this installation read itself.
    read: Option<u64>,
    /// The highest number heard from another member of the map.
    heard: Option<u64>,
}

impl Kills {
    /// Every kill, the latest first.
    pub fn iter(&self) -> impl Iterator<Item = &Kill> {
        self.by_time.values().rev()
    }

    /// The highest number of zKillboard's feed known to have been read, by
    /// this installation or, as far as this map's other members say, by any
    /// of them. They can make one up.
    pub fn number(&self) -> Option<u64> {
        self.read.max(self.heard)
    }

    /// The highest number another member of this map said has been read.
    pub fn heard_number(&self) -> Option<u64> {
        self.heard
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.by_time.is_empty()
    }

    pub(crate) fn contains(&self, id: KillmailId) -> bool {
        self.times.contains_key(&id)
    }

    /// Takes out the latest kill.
    pub(crate) fn pop_latest(&mut self) -> Option<Kill> {
        let (_, kill) = self.by_time.pop_last()?;
        self.times.remove(&kill.id);
        Some(kill)
    }

    /// Takes in what this installation read itself: `number`'s file, with
    /// `kill` if it had a recent one. Says whether anything changed.
    pub(crate) fn read(&mut self, kill: Option<Kill>, number: u64) -> bool {
        let new_kill = kill.is_some_and(|kill| self.put(kill));
        raise(&mut self.read, Some(number)) || new_kill
    }

    /// Takes in what another member of the map sent, as at `now`. A kill
    /// already held stays as it is, whoever it came from. Says whether
    /// anything changed.
    pub(crate) fn hear(&mut self, news: &KillNews, now: Timestamp) -> bool {
        let latest = Timestamp(now.0.saturating_add(MAX_KILL_AHEAD.as_millis() as i64));
        let mut changed = false;
        for kill in &news.kills {
            let possible = kill.is_recent_at(now) && kill.killed_at <= latest;
            if possible && !self.contains(kill.id) && !self.is_older_than_all(kill) {
                changed |= self.put(*kill);
            }
        }
        raise(&mut self.heard, news.number) || changed
    }

    /// Whether `kill` is older than everything here and there is no room for
    /// it. If it were still put in when heard, members could pass a kill
    /// that each has dropped for newer ones around for ever.
    fn is_older_than_all(&self, kill: &Kill) -> bool {
        self.by_time.len() >= MAX_KILLS
            && (self.by_time.first_key_value())
                .is_some_and(|(oldest, _)| (kill.killed_at, kill.id) < *oldest)
    }

    /// Puts in `kill`, in place of any other copy of it. Says whether
    /// anything changed.
    pub(crate) fn put(&mut self, kill: Kill) -> bool {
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

    /// Takes in all of `own`. Says whether anything changed.
    pub(crate) fn read_all(&mut self, own: &OwnKills) -> bool {
        let mut changed = raise(&mut self.read, own.0.read);
        for kill in own.0.iter() {
            changed |= self.put(*kill);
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

/// Raises `number` to `to` if that is higher, and says whether it is.
fn raise(number: &mut Option<u64>, to: Option<u64>) -> bool {
    let higher = to > *number;
    if higher {
        *number = to;
    }
    higher
}

/// What the installation read from zKillboard itself, the newest at most
/// [`MAX_KILLS`]. Nothing heard in a map goes in.
#[derive(Debug, Default)]
pub(crate) struct OwnKills(Kills);

impl OwnKills {
    /// Takes in what was just read, as [`Kills::read`] does.
    pub(crate) fn read(&mut self, kill: Option<Kill>, number: u64) {
        self.0.read(kill, number);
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
                let kill = read.is_recent().then_some(read.kill);
                installation.keep_read(kill, read.number);
                self.reached(read.number, at);
            }
            Polled::Skipped { number } => {
                installation.keep_read(None, number);
                self.reached(number, at);
            }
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
