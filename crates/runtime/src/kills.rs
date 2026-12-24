//! Recent kills (spec #382 §3, ADR 0019), in memory only.
//!
//! There are two kinds of collection:
//!
//! - the installation's own ([`OwnKills`]): what it read from zKillboard
//!   itself. It goes to every map, to maps created or joined later, and to
//!   a disconnected gated map once it is connected again (§12.4);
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

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::time::Duration;

use polarized_core::{Kill, KillmailId, Timestamp};
use polarized_net::KillNews;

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
    /// The highest number this installation read itself with none left out
    /// before it: the recent kills up to it are all here.
    read: Option<u64>,
    /// The highest number heard from another member of the map.
    heard: Option<u64>,
    /// Numbers heard that turned out to have no file. They count for
    /// nothing when they are heard again.
    made_up: BTreeSet<u64>,
    /// How many messages other members of the map sent with something in
    /// them, since the last of `reconnections`.
    messages: u64,
    /// How often a character was switched on in a gated map that had none.
    reconnections: u64,
}

impl Kills {
    /// Every kill, the latest first.
    pub fn iter(&self) -> impl Iterator<Item = &Kill> {
        self.by_time.values().rev()
    }

    /// The number of zKillboard's feed up to which the map has every recent
    /// kill: read by this installation or, as far as the map's other members
    /// say, by one of them. They can make one up.
    pub fn number(&self) -> Option<u64> {
        self.read.max(self.heard)
    }

    /// The highest number another member of this map said has been read.
    pub fn heard_number(&self) -> Option<u64> {
        self.heard
    }

    /// How many messages with a kill, or a higher number, other members of
    /// this map have sent, since the last of
    /// [`reconnections`](Self::reconnections) if there was one.
    pub(crate) fn messages(&self) -> u64 {
        self.messages
    }

    /// How often the map was connected again after it was disconnected, by
    /// switching a character on. What was heard before says nothing about
    /// whether anyone sends kills now.
    pub(crate) fn reconnections(&self) -> u64 {
        self.reconnections
    }

    /// Whether `number` was heard and has no file.
    pub(crate) fn is_made_up(&self, number: u64) -> bool {
        self.made_up.contains(&number)
    }

    /// Forgets `number`, the highest one heard, which has no file, and
    /// ignores it from now on (ADR 0020). Says whether it was that.
    pub(crate) fn drop_number(&mut self, number: u64) -> bool {
        let heard = self.heard == Some(number);
        if heard {
            self.heard = None;
            self.made_up.insert(number);
        }
        heard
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
    /// `kill` if it had a recent one. It has read every file after the one
    /// numbered `after`, or every one with a recent kill if that is `None`.
    /// Says whether anything changed.
    ///
    /// If this map's kills don't go up to `after`, some are left out, so
    /// `number` isn't kept: the other members would take it that they have
    /// those too, and stop reading.
    pub(crate) fn read(&mut self, kill: Option<Kill>, number: u64, after: Option<u64>) -> bool {
        let new_kill = kill.is_some_and(|kill| self.put(kill));
        let complete = after.is_none() || self.number() >= after;
        (complete && raise(&mut self.read, Some(number))) || new_kill
    }

    /// Takes in what another member of the map sent, as at `now`. A kill
    /// already held stays as it is, whoever it came from. Says whether
    /// anything changed.
    pub(crate) fn hear(&mut self, news: &KillNews, now: Timestamp) -> bool {
        let latest = Timestamp(now.0.saturating_add(MAX_KILL_AHEAD.as_millis() as i64));
        let mut changed = false;
        let mut something = false;
        for kill in &news.kills {
            let possible = kill.is_recent_at(now) && kill.killed_at <= latest;
            something |= possible;
            if possible && !self.contains(kill.id) {
                changed |= self.put(*kill);
            }
        }
        let number = news.number.filter(|number| !self.is_made_up(*number));
        let higher = raise(&mut self.heard, number);
        if something || higher {
            self.messages += 1;
        }
        higher || changed
    }

    /// Puts in `kill`, in place of any other copy of it. When full, one
    /// older than all the others changes nothing: members would pass a kill
    /// they had dropped around for ever otherwise. Says whether anything
    /// changed.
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
        let mut changed = raise(&mut self.read, own.kills.read);
        if let Some((after, number)) = own.stretch
            && self.number() >= after
        {
            changed |= raise(&mut self.read, Some(number));
        }
        for kill in own.kills.iter() {
            changed |= self.put(*kill);
        }
        changed
    }

    /// The map is connected again: takes in all of `own`, as it got none of
    /// it meanwhile. Says whether that changed anything.
    pub(crate) fn reconnect(&mut self, own: &OwnKills) -> bool {
        self.messages = 0;
        self.reconnections += 1;
        self.read_all(own)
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
pub(crate) struct OwnKills {
    kills: Kills,
    /// The files read last, with none left out: those after the first
    /// number, or every one with a recent kill if that is `None`, up to the
    /// second. A map that has the kills up to the first has them up to the
    /// second with these.
    stretch: Option<(Option<u64>, u64)>,
}

impl OwnKills {
    /// Takes in what was just read, as [`Kills::read`] does.
    pub(crate) fn read(&mut self, kill: Option<Kill>, number: u64, after: Option<u64>) {
        self.kills.read(kill, number, after);
        self.stretch = Some((after, number));
    }

    /// Drops the kills that aren't recent at `at`.
    pub(crate) fn age_out(&mut self, at: Timestamp) {
        self.kills.age_out(at);
    }
}
