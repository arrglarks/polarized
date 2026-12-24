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
//!
//! This machine's clock, which can be wrong, decides only which kills are
//! shown. One too old by it is still held, to be passed on, until a newer
//! kill shows that it is old whatever the time ([`Kills::age_out`]).

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::time::{Duration, SystemTime};

use polarized_core::{Kill, KillmailId, RECENT_KILL, Timestamp};
use polarized_net::KillNews;

/// How many kills a map holds at most: the newest.
pub const MAX_KILLS: usize = 5000;
/// How far in the future a kill heard from a member may be, as this clock
/// may be slow. Later ones are dropped (§12.2): they are made up, or this
/// clock is slower than that, so the numbers of the member that sent them
/// don't count any more.
pub const MAX_KILL_AHEAD: Duration = Duration::from_secs(5 * 60);

/// Kills, each once, by the killmail ID, the newest at most [`MAX_KILLS`],
/// and how far the feed they came from has been read.
#[derive(Debug, Clone, Default)]
pub struct Kills {
    by_time: BTreeMap<(Timestamp, KillmailId), Kill>,
    times: HashMap<KillmailId, Timestamp>,
    /// Kills from before this are too old by this machine's clock.
    recent_from: Option<Timestamp>,
    /// The highest number this installation read itself with none left out
    /// before it: the recent kills up to it are all here.
    read: Option<u64>,
    /// What `read` was before it was raised on the word of a number heard,
    /// if it was: what lies between is missing if that one is made up.
    read_for_sure: Option<Option<u64>>,
    /// The highest number heard from another member of the map.
    heard: Option<u64>,
    /// Numbers heard that turned out to have no file. They count for
    /// nothing when they are heard again.
    made_up: BTreeSet<u64>,
    /// How often kills of a peer were dropped for coming too fast, and for
    /// how many of these times the feed has been read to its end since.
    losses: u64,
    made_good: u64,
    /// How many messages other members of the map sent with something in
    /// them, since the last of `reconnections`.
    messages: u64,
    /// How often a character was switched on in a gated map that had none.
    reconnections: u64,
}

impl Kills {
    /// Every recent kill, the latest first.
    pub fn iter(&self) -> impl Iterator<Item = &Kill> {
        let recent = (self.recent_from.unwrap_or(EVER), KillmailId(0))..;
        self.by_time.range(recent).map(|(_, kill)| kill).rev()
    }

    /// Every kill held, the latest first: also those that are too old only
    /// by this machine's clock.
    pub(crate) fn held(&self) -> impl Iterator<Item = &Kill> {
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
    /// ignores it from now on (ADR 0020), with what was taken to be complete
    /// because of it. Says whether it was that.
    pub(crate) fn drop_number(&mut self, number: u64) -> bool {
        let heard = self.heard == Some(number);
        if heard {
            self.heard = None;
            self.made_up.insert(number);
            if let Some(read) = self.read_for_sure.take() {
                self.read = read;
            }
        }
        heard
    }

    /// Notes that kills of a peer were dropped which came too fast. Gives a
    /// number to ask [`is_made_good`](Self::is_made_good) with.
    pub(crate) fn note_loss(&mut self) -> u64 {
        self.losses += 1;
        self.losses
    }

    pub(crate) fn losses(&self) -> u64 {
        self.losses
    }

    /// Whether the map has the kills it lost then, if there are such kills:
    /// the whole feed has been read since.
    pub(crate) fn is_made_good(&self, loss: u64) -> bool {
        loss <= self.made_good
    }

    /// This installation found that the feed goes no further than `number`,
    /// having asked when there had been `losses`.
    pub(crate) fn read_to_end(&mut self, number: u64, losses: u64) {
        if self.read >= Some(number) {
            self.made_good = self.made_good.max(losses);
        }
    }

    /// Those of `heard` that aren't held and may be real and recent at
    /// `now`. One too old by this machine's clock may be, unless another of
    /// them, or of those held, shows that it is.
    pub(crate) fn missing<'a>(
        &self,
        heard: &'a [Kill],
        now: Timestamp,
    ) -> impl Iterator<Item = &'a Kill> {
        let possible = latest_possible(now);
        let latest = (heard.iter().map(|kill| kill.killed_at))
            .filter(|at| *at <= possible)
            .chain(self.latest())
            .max();
        let old = latest.map_or(EVER, recent_from);
        heard.iter().filter(move |kill| {
            kill.is_plausible()
                && !self.contains(kill.id)
                && (kill.is_recent_at(now) || kill.killed_at >= old)
        })
    }

    /// When the latest kill held happened.
    fn latest(&self) -> Option<Timestamp> {
        self.by_time.last_key_value().map(|((at, _), _)| *at)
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
        self.read_on(number, after) || new_kill
    }

    /// Raises `read` to `number` if this map has every kill up to there with
    /// those from the files after `after`. Says whether it did.
    fn read_on(&mut self, number: u64, after: Option<u64>) -> bool {
        if after.is_none() || self.read_for_sure.unwrap_or(self.read) >= after {
            self.read_for_sure = None;
        } else if self.number() >= after {
            self.read_for_sure.get_or_insert(self.read);
        } else {
            return false;
        }
        raise(&mut self.read, Some(number))
    }

    /// Takes in what another member of the map sent, as at `now`: its
    /// number only if that `counts`. A kill already held stays as it is,
    /// whoever it came from. Says whether anything changed.
    pub(crate) fn hear(&mut self, news: &KillNews, counts: bool, now: Timestamp) -> bool {
        let mut changed = self.show_from(self.recent_from.max(Some(recent_from(now))));
        let latest = latest_possible(now);
        let possible = |kill: &Kill| kill.is_plausible() && kill.killed_at <= latest;
        let something = (news.kills.iter()).any(|kill| possible(kill) && kill.is_recent_at(now));
        let missing: Vec<Kill> = self.missing(&news.kills, now).copied().collect();
        for kill in missing.into_iter().filter(possible) {
            if !self.contains(kill.id) {
                changed |= self.put(kill);
            }
        }
        let number = news
            .number
            .filter(|number| counts && !self.is_made_up(*number));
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
        if let Some((after, number)) = own.stretch {
            changed |= self.read_on(number, after);
        }
        changed |= self.show_from(self.recent_from.max(own.kills.recent_from));
        for kill in own.kills.held() {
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

    /// Leaves out the kills that aren't recent at `at`, by this machine's
    /// clock. They are gone for good only once a newer kill shows that they
    /// are too old, as for the other members they may not be. Says whether
    /// the recent ones changed.
    pub(crate) fn age_out(&mut self, at: Timestamp) -> bool {
        let now = recent_from(at);
        let changed = self.show_from(Some(now));
        let old = self
            .latest()
            .map_or(now, |latest| now.min(recent_from(latest)));
        while let Some(oldest) = self.by_time.first_entry() {
            if oldest.get().killed_at >= old {
                break;
            }
            self.times.remove(&oldest.remove().id);
        }
        changed
    }

    /// Shows the kills from `from` on only. Says whether that changes which
    /// are shown.
    fn show_from(&mut self, from: Option<Timestamp>) -> bool {
        let before = std::mem::replace(&mut self.recent_from, from).unwrap_or(EVER);
        let from = from.unwrap_or(EVER);
        let between = (before.min(from), KillmailId(0))..(before.max(from), KillmailId(0));
        self.by_time.range(between).next().is_some()
    }
}

/// How often [`keep_ageing_kills`] calls.
const AGE_TICK: Duration = Duration::from_secs(1);

/// Calls `age_out` with the time now and every second after, until dropped:
/// it is to call [`Installation::age_out_kills`](crate::Installation::age_out_kills).
/// Run it beside [`FeedTurns`](crate::FeedTurns), not in turn with it, as a
/// request can take a while.
pub async fn keep_ageing_kills(mut age_out: impl FnMut(SystemTime)) {
    loop {
        age_out(SystemTime::now());
        tokio::time::sleep(AGE_TICK).await;
    }
}

/// Before every kill.
const EVER: Timestamp = Timestamp(i64::MIN);

/// How far back a kill is recent at `at`.
fn recent_from(at: Timestamp) -> Timestamp {
    Timestamp(at.0.saturating_sub(RECENT_KILL.as_millis() as i64))
}

/// When a kill heard at `now` may have happened at the latest.
pub(crate) fn latest_possible(now: Timestamp) -> Timestamp {
    Timestamp(now.0.saturating_add(MAX_KILL_AHEAD.as_millis() as i64))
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
    /// See [`Installation::set_clock_ahead`](crate::Installation::set_clock_ahead).
    #[cfg(feature = "fixtures")]
    pub(crate) clock_ahead: i64,
}

impl OwnKills {
    /// Takes in what was just read, as [`Kills::read`] does.
    pub(crate) fn read(&mut self, kill: Option<Kill>, number: u64, after: Option<u64>) {
        self.kills.read(kill, number, after);
        self.stretch = Some((after, number));
    }

    /// Drops the kills that are too old at `at`, as [`Kills::age_out`] does.
    pub(crate) fn age_out(&mut self, at: Timestamp) {
        self.kills.age_out(at);
    }
}
