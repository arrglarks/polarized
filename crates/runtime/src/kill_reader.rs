//! Who reads zKillboard's feed (spec #382 §5, ADR 0020): when this
//! installation does, for which of its maps, and from which number on.
//!
//! In each map the member furthest ahead in the feed reads it. The numbers
//! the members send with their kills are all that decides it:
//!
//! - while the number heard in a map keeps rising, someone else reads for
//!   it. Once it hasn't risen for [`NO_NEWS_AFTER`] and a random part of
//!   [`WAIT_SPREAD`], the map is this installation's to read for;
//! - it stays so until a number is heard in it that is higher than the one
//!   this installation has got to. A map it is ahead in while it reads for
//!   another is its to read for at once, as that one's reader stops.
//!
//! The feed is read as long as any map is this installation's to read for.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, SystemTime};

use polarized_core::{MapId, RECENT_KILL};

use crate::kill_feed::{FeedState, KillFeed, Polled, Start};
use crate::kills::Kills;
use crate::{Installation, Member, random};

/// How long no other member of a map has sent kills before that is worth
/// saying. This installation starts reading for the map at most
/// [`WAIT_SPREAD`] later.
pub const NO_NEWS_AFTER: Duration = Duration::from_secs(120);

/// The most that is added to [`NO_NEWS_AFTER`], at random, so that usually
/// only one member steps in when the reader stops.
pub const WAIT_SPREAD: Duration = Duration::from_secs(60);

/// More time than this between two steps means that the computer slept: a
/// step can only take as long as a request.
const ASLEEP: Duration = Duration::from_secs(60);

/// Decides when the installation reads zKillboard's feed (ADR 0020), and
/// hands its maps what it reads.
///
/// The app and the always-on member each have one, and call
/// [`step`](Self::step) whenever [`wait`](Self::wait) has passed, or
/// [`rest`](Self::rest) instead while the user has kills switched off:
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
    /// The random part of every wait, if it is fixed.
    spread: Option<Duration>,
    state: Mutex<State>,
}

/// Where a map's kills come from now ([`KillReader::source`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KillSource {
    /// Another member sends them, and has within [`NO_NEWS_AFTER`].
    AnotherMember,
    /// Nobody sends any, and this installation waits before it reads them
    /// itself.
    NoNews {
        /// When another member last sent some, if any has since this
        /// installation started, or since a character was switched on in a
        /// gated map that had none.
        since: Option<SystemTime>,
        /// When this installation starts reading, if nobody else does.
        reads_at: SystemTime,
    },
    /// This installation reads them, or tries to: no other member has sent
    /// any lately, or it is ahead of them.
    ThisInstallation(FeedState),
}

#[derive(Default)]
struct State {
    /// The installation's maps, as at the last step. One that is
    /// disconnected isn't there, so it starts afresh once it is back.
    maps: BTreeMap<MapId, MapFeed>,
    /// When that was.
    stepped: Option<SystemTime>,
    /// The reading going on, if any.
    reading: Option<Reading>,
    /// How far the installation has ever read.
    reached: Option<Reached>,
}

/// What a map's other members say of the feed.
#[derive(Debug)]
struct MapFeed {
    /// The highest number heard, and when it last rose or the wait for that
    /// began.
    heard: Option<u64>,
    since: SystemTime,
    /// How long after `since` this installation starts reading.
    wait: Duration,
    /// [`Kills::reconnections`]: with another one, all this is out of date.
    reconnections: u64,
    /// How many messages the others had sent, and when the last one came.
    messages: u64,
    sent_at: Option<SystemTime>,
    /// Whether this installation is to read for the map.
    ours: bool,
}

/// One stretch of reading, with no file left out.
#[derive(Debug, Clone, Copy)]
struct Reading {
    /// The number it has got to: the last one read, or the one it started
    /// after. `None` while it looks for the first recent kill.
    number: Option<u64>,
    /// The number it started after, or `None` if it started with the recent
    /// kills.
    after: Option<u64>,
    started: SystemTime,
}

/// How far the installation has read.
#[derive(Debug, Clone, Copy)]
struct Reached {
    /// The last number read.
    number: u64,
    /// When reading was last there.
    at: SystemTime,
}

impl KillReader {
    /// It reads nothing until the first [`step`](Self::step).
    pub fn new(feed: impl KillFeed + 'static) -> Self {
        Self {
            feed: Box::new(feed),
            spread: None,
            state: Mutex::default(),
        }
    }

    /// Adds `spread` to [`NO_NEWS_AFTER`] every time, instead of a random
    /// part of [`WAIT_SPREAD`]. For tests.
    pub fn with_spread(mut self, spread: Duration) -> Self {
        self.spread = Some(spread);
        self
    }

    /// Starts or stops reading for `installation`'s maps as at `at`, the
    /// time now, and makes the next request if one is due: one at most.
    /// With no maps, or only disconnected gated ones, nothing is read.
    ///
    /// Call it at least once a second, whether or not anything is read: a
    /// longer gap than a request can take counts as the computer having
    /// slept.
    pub async fn step(&self, installation: &Installation, at: SystemTime) {
        let members = members_taking_kills(installation);
        self.decide(&members, at);
        // What is dropped from now on may be in files that come after the
        // request.
        let losses = |member: &Member| member.kills().borrow().losses();
        let losses: Vec<u64> = members.iter().map(losses).collect();
        match self.feed.poll(at).await {
            Polled::Read(read) => {
                let kill = read.is_recent().then_some(read.kill);
                let after = self.lock().read(read.number, at);
                installation.keep_read(kill, read.number, after);
            }
            Polled::Skipped { number } => {
                let after = self.lock().read(number, at);
                installation.keep_read(None, number, after);
            }
            Polled::NoFile => {
                let members: Vec<_> = members.into_iter().zip(losses).collect();
                self.nothing_newer(&members, at);
            }
            Polled::Missing { number } => {
                let members = members_taking_kills(installation);
                if !self.lock().drop_number(&members, number) {
                    // It isn't the highest one heard: a higher one came
                    // meanwhile, or it was read here over a day ago.
                    self.start(&mut self.lock(), None, at);
                }
                self.decide(&members, at);
            }
            Polled::NotDue | Polled::Searching | Polled::Failed(_) => {}
        }
    }

    /// In place of a [`step`](Self::step) while the user has kills switched
    /// off, as often: makes no request, and stops reading. The members
    /// still pass on what they hear.
    ///
    /// The next step after it goes as when the installation starts: it
    /// waits for the other members again, except in a map without any.
    pub fn rest(&self, installation: &Installation, at: SystemTime) {
        let mut state = self.lock();
        if state.reading.take().is_some() {
            self.feed.stop();
        }
        state.stepped = Some(at);
        let mut maps = BTreeMap::new();
        for member in members_taking_kills(installation) {
            let id = member.map_id();
            let kills = member.kills();
            let kills = kills.borrow();
            let mut map = (state.maps.remove(&id))
                .filter(|map| map.reconnections == kills.reconnections())
                .unwrap_or_else(|| MapFeed::new(kills.reconnections(), at, self.new_wait()));
            // Noted all the same, to know afterwards when the last came.
            map.note(&kills, at);
            map.wait_from(at, self.new_wait());
            map.ours = false;
            maps.insert(id, map);
        }
        state.maps = maps;
    }

    /// How long after `at` the next [`step`](Self::step) can do something:
    /// at most a second, since the maps may change meanwhile.
    pub fn wait(&self, at: SystemTime) -> Duration {
        const LONGEST: Duration = Duration::from_secs(1);
        self.feed.due().map_or(LONGEST, |due| {
            due.duration_since(at).unwrap_or_default().min(LONGEST)
        })
    }

    /// Where `member`'s map gets its kills, as at the last
    /// [`step`](Self::step). A message that came since counts at once, so it
    /// never says that this installation can't read them while another
    /// member is sending some.
    pub fn source(&self, member: &Member) -> KillSource {
        let state = self.lock();
        let kills = member.kills();
        let kills = kills.borrow();
        let map = (state.maps.get(&member.map_id()))
            .filter(|map| map.reconnections == kills.reconnections());
        let (Some(map), Some(at)) = (map, state.stepped) else {
            // Whatever the feed does, it isn't for this map yet.
            return match kills.messages() {
                0 => KillSource::ThisInstallation(FeedState::Stopped),
                _ => KillSource::AnotherMember,
            };
        };
        let feed = self.feed.state();
        let lately = |sent: SystemTime| at < sent + NO_NEWS_AFTER;
        let sent = kills.messages() != map.messages || map.sent_at.is_some_and(lately);
        let works = !matches!(
            feed,
            FeedState::Stopped | FeedState::Failing { .. } | FeedState::Blocked { .. }
        );
        if sent && !(map.ours && works) {
            KillSource::AnotherMember
        } else if feed == FeedState::Stopped && !member.known_peers().is_empty() {
            KillSource::NoNews {
                since: map.sent_at,
                reads_at: map.since + map.wait,
            }
        } else {
            KillSource::ThisInstallation(feed)
        }
    }

    /// Notes what was heard in `members`' maps by `at`, and starts, moves or
    /// stops the reading for it.
    fn decide(&self, members: &[Member], at: SystemTime) {
        let mut state = self.lock();
        let slept = (state.stepped.replace(at))
            .is_some_and(|last| at.duration_since(last).is_ok_and(|gap| gap > ASLEEP));
        let ids: BTreeSet<MapId> = members.iter().map(Member::map_id).collect();
        state.maps.retain(|id, _| ids.contains(id));
        let got_to = state.reading.and_then(|reading| reading.number);
        // The lowest number of the maps to read for, if there are any.
        let mut lowest: Option<Option<u64>> = None;
        for member in members {
            let kills = member.kills();
            let kills = kills.borrow();
            let new = || MapFeed::new(kills.reconnections(), at, self.new_wait());
            let map = state.maps.entry(member.map_id()).or_insert_with(new);
            if map.reconnections != kills.reconnections() {
                // Off and on again since the last step.
                *map = new();
            }
            if slept && !map.ours {
                // As after starting up: what was sent meanwhile is still to
                // come.
                map.wait_from(at, self.new_wait());
            }
            if map.note(&kills, at) {
                map.wait_from(at, self.new_wait());
                map.ours &= map.heard <= got_to;
            }
            map.ours |= at >= map.since + map.wait || member.known_peers().is_empty();
            // Reading for another map, it is ahead in this one too, so
            // whoever read for it stops.
            map.ours |= got_to.is_some() && kills.number() == got_to && map.heard < got_to;
            if map.ours {
                let number = kills.number();
                lowest = Some(lowest.map_or(number, |lowest| lowest.min(number)));
            }
        }
        match (lowest, state.reading) {
            (None, None) => {}
            (None, Some(_)) => {
                self.feed.stop();
                state.reading = None;
            }
            // A map can have missed what this installation left out.
            (Some(lowest), Some(reading)) if lowest >= reading.number => {}
            (Some(lowest), _) => self.start(&mut state, lowest, at),
        }
    }

    /// Reads on after `number`, the last one a map has the kills of, or from
    /// the recent kills on if there is none.
    fn start(&self, state: &mut State, number: Option<u64>, at: SystemTime) {
        let own = state.reached.filter(|own| Some(own.number) == number);
        let from = match (number, own) {
            (None, _) => Start::Recent,
            (Some(number), None) => Start::After(number),
            // Read here, so it is there. The next number's file may be gone
            // once that was longer ago than a kill is recent.
            (Some(number), Some(own)) => {
                match (at.duration_since(own.at)).is_ok_and(|since| since <= RECENT_KILL) {
                    true => Start::At(number.saturating_add(1)),
                    false => Start::Recent,
                }
            }
        };
        let after = number.filter(|_| from != Start::Recent);
        state.reading = Some(Reading {
            number: after,
            after,
            started: at,
        });
        self.feed.start(from);
    }

    /// The feed has nothing yet after the number the reading has got to. So
    /// a higher one heard long ago, in a map this installation reads for, is
    /// made up: its members would wait for it for ever.
    ///
    /// `members` are those of the maps, each with its [`Kills::losses`] from
    /// before the request.
    fn nothing_newer(&self, members: &[(Member, u64)], at: SystemTime) {
        let mut state = self.lock();
        let Some(got_to) = state.reading.and_then(|reading| reading.number) else {
            return;
        };
        // Not while it waits for the file after someone else's number.
        if let Some(reached) = state.reached.as_mut().filter(|own| own.number == got_to) {
            reached.at = at;
        }
        for (member, losses) in members {
            member.feed_ends(got_to, *losses);
            // As at the start of the step. One heard since may be real:
            // another member can have asked just after this one.
            let heard = (state.maps.get(&member.map_id())).and_then(|map| map.heard);
            if let Some(heard) = heard.filter(|heard| *heard > got_to) {
                state.drop_number(std::slice::from_ref(member), heard);
            }
        }
    }

    fn new_wait(&self) -> Duration {
        NO_NEWS_AFTER
            + self.spread.unwrap_or_else(|| {
                let millis = WAIT_SPREAD.as_millis() as u64 + 1;
                Duration::from_millis(u64::from_le_bytes(random()) % millis)
            })
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// The members of `installation` to read for: those of all its maps but the
/// disconnected gated ones.
fn members_taking_kills(installation: &Installation) -> Vec<Member> {
    let mut members = installation.members();
    members.retain(|member| !member.is_disconnected());
    members
}

impl State {
    /// `number`'s file was read at `at`. Gives the number after which every
    /// file has been read, or `None` if every one with a recent kill has.
    fn read(&mut self, number: u64, at: SystemTime) -> Option<u64> {
        self.reached = Some(Reached { number, at });
        let reading = self.reading.as_mut()?;
        reading.number = Some(number);
        // What was uploaded before it started isn't recent for ever.
        let long = (at.duration_since(reading.started)).is_ok_and(|since| since > RECENT_KILL);
        if long {
            reading.after = None;
        }
        reading.after
    }

    /// `number` has no file: the maps of `members` this installation reads
    /// for that heard it ignore it from now on. Each map finds out for
    /// itself: someone in two of them could tell from it otherwise that two
    /// members are the same installation (ADR 0003). Says whether any did.
    fn drop_number(&mut self, members: &[Member], number: u64) -> bool {
        let mut any = false;
        for member in members {
            if let Some(map) = self.maps.get_mut(&member.map_id())
                && map.ours
                && member.drop_kill_number(number)
            {
                map.heard = None;
                any = true;
            }
        }
        any
    }
}

impl MapFeed {
    /// Of a map first seen at `at`: when the installation started, or the
    /// map was added or connected again.
    fn new(reconnections: u64, at: SystemTime, wait: Duration) -> Self {
        Self {
            reconnections,
            heard: None,
            since: at,
            wait,
            messages: 0,
            sent_at: None,
            ours: false,
        }
    }

    fn wait_from(&mut self, at: SystemTime, wait: Duration) {
        self.since = at;
        self.wait = wait;
    }

    /// Notes what has been heard by `at`. Says whether the number rose.
    fn note(&mut self, kills: &Kills, at: SystemTime) -> bool {
        if kills.messages() != self.messages {
            self.messages = kills.messages();
            self.sent_at = Some(at);
        }
        // With the clock set back, nothing is still to come.
        self.sent_at = self.sent_at.map(|sent| sent.min(at));
        self.since = self.since.min(at);
        let rose = kills.heard_number() > self.heard;
        self.heard = kills.heard_number();
        rose
    }
}
