//! Polling ESI for each character's location, online status and ship.
//!
//! # ESI's limits (checked against CCP's docs, December 2026)
//!
//! - **Rate limits** are token buckets per *rate-limit group* and *user*. For
//!   authenticated routes the user is `<application ID>:<character ID>`, so
//!   every installation shares Polarized's client ID but each character has
//!   its own buckets: one user's polling never eats into another's. (Only
//!   unauthenticated routes are keyed by source IP.) Location, online and
//!   ship are all in group `char-location`: 1200 tokens per 15-minute
//!   floating window. A 2xx costs 2 tokens, a 304 costs 1, a 4xx 5 and a
//!   5xx none. An empty bucket answers **429** with `Retry-After`, for that
//!   character only, so a 429 pauses only that character.
//! - **The error limit** (100 non-2xx/3xx responses per minute, shown in
//!   `X-ESI-Error-Limit-Remain` / `-Reset`) is older and coarser: once it is
//!   used up ESI answers **420** on every route until the window resets. CCP's
//!   docs don't say what it is keyed on; it is not per character, so a 420
//!   pauses every character, and the poller stops early when few errors are
//!   left. CCP bans clients that ignore it (bans are by IP). This is a
//!   deliberate deviation from #46, which asks for `Retry-After` to be
//!   handled per character: that holds for 429, but after a 420 every
//!   character's next request would be refused too, and each refusal counts
//!   against the same limit.
//! - **Caches**: location and ship are cached for 5 s, online status for
//!   60 s. A route is never asked again before its `Expires`, and `ETag` /
//!   `If-None-Match` turns an unchanged answer into a cheaper 304.
//!
//! The intervals below stay far inside the budget: in space a character
//! costs at most 12 location + 2 ship + 1 online requests a minute, which is
//! under 30 tokens a minute (450 per 15 minutes, of 1200) even if every
//! answer is a 200. Docked characters are asked every 15 s, offline ones only
//! whether they are online, once a minute.
//!
//! After a logged change of system (see below) location and ship are both
//! asked every 5 s, for at most 30 s. A character whose log names new systems
//! so often that this never ends costs 12 location + 12 ship + 1 online
//! requests a minute, at most 50 tokens (750 per 15 minutes, of 1200).
//!
//! A failed ship or online status request leaves the location's pace as it is
//! and is made again later, so it adds nothing to that. A character that logs
//! off while its online status can't be read costs as much as an online one
//! until it can.
//!
//! Early retries (see "Failures") follow a request without an answer. A 5xx
//! was free. If ESI's answers come too late but still count, every other
//! request may be a retry, which makes at most 30 requests a minute at the
//! faster pace: 60 tokens (900 per 15 minutes).
//!
//! Failures also count against the error limit, which all characters share.
//! So after more than 20 unanswered requests in a minute ([`OUTAGE`]) each
//! further one pauses all polling for its character for a minute, whatever it
//! asked. In an outage each character soon fails once a minute, plus once per
//! logged change.
//!
//! # Jumps
//!
//! A jump is a change of system between two location answers in a row, the
//! second asked on time (see [`JUMP_GAP_SLACK`]). After any gap in polling,
//! such as a 420 or 429 pause, failures, the character being offline or the
//! machine sleeping, the old system may be several jumps back, so the new
//! system is taken as a fresh starting point instead of a jump.
//!
//! A jump is known once the location is. If a later request of the same poll
//! fails, such as the ship's, it is still reported, unless it has to wait for
//! the ship (see below).
//!
//! # Respawns
//!
//! A pod death, self-destruct or clone jump between two polls looks exactly
//! like a jump from location alone. A jump into known space or Thera is
//! flagged as a respawn ([`Jump::respawned`]) when the character is docked on
//! arrival and in a capsule ([`CAPSULE_TYPE_IDS`]), since that is where a
//! clone wakes up.
//!
//! Nobody wakes up in a clone anywhere else in J-space, so an arrival there
//! is always a jump, docked in a capsule or not, and is reported at once
//! (rule E1 of #541).
//!
//! The ship must be read after the change of system: the one on hand may be
//! up to [`SHIP_INTERVAL`] old. So a docked arrival in known space or Thera
//! asks for the ship in the same poll, whatever [`SHIP_INTERVAL`] says. If
//! the ship's cache hasn't expired yet, ESI would only repeat the answer on
//! hand, which may be from before the change, so the jump waits (at most
//! ESI's 5 s cache time) until the ship can be asked again, and is reported
//! then. It also waits if asking for the ship fails. If the ship can't be
//! asked on time (see [`JUMP_GAP_SLACK`]), such as when the pause after a
//! failure is longer than that, the change of system is dropped, as after
//! any gap in polling: by then the character may have boarded another ship.
//!
//! After a server error or a request that gets no answer the ship is asked
//! once more after [`SHIP_RETRY`], if that is on time.
//!
//! ESI can't tell a respawn from a character in a capsule that jumps into
//! known space or Thera and docks within one location poll: that is flagged as
//! a respawn too (#274).
//!
//! # Logged changes
//!
//! When a character's Local chat log names a new system, the caller says so
//! with [`Poller::ask_soon`]. ESI is then asked for the character's location
//! and ship as soon as their caches have expired, even if it is docked or
//! shown offline, which can be 60 s out of date (rule E2 of #541). That ends
//! once ESI, asked since the change was read, has named the system and then
//! the ship, or after [`LOGGED_CHANGE_LIMIT`]. If the log's name for the
//! system can't be used, only the latter ends it (rule C5). An answer asked for earlier
//! doesn't count, such as that of a poll under way when the log was read: it
//! may be from an earlier visit.
//!
//! Only the intervals change: 420 and 429 pauses, `Retry-After` and the error
//! limit hold as always, as does what counts as a gap in polling.
//!
//! # Failures
//!
//! These pause all polling for the character, which is a gap:
//!
//! - a 429, or any other failure with a `Retry-After`: for as long as ESI
//!   says.
//! - a request that ESI refuses: for [`DEFAULT_RETRY`].
//! - a location request that gets no answer, which is a server error, a
//!   timeout or a failed connection. It is retried early, after pauses that
//!   grow to [`DEFAULT_RETRY`] while it keeps failing ([`LOCATION_RETRIES`]).
//!   The first retry is on time by the rule for gaps, which is as always.
//! - any request that gets no answer during an outage (see "ESI's limits"):
//!   for [`DEFAULT_RETRY`].
//!
//! Otherwise a ship or online status request that gets no answer waits
//! alone, for [`DEFAULT_RETRY`]: the location is still asked for as usual, so
//! no jump is lost. The character's status says `EsiError` until the request
//! has been made again.
//!
//! - The ship waits as briefly as the location does while a logged change is
//!   being asked about. The one that settles a docked arrival is asked for at
//!   once, even if an earlier one failed, and once more soon after (see
//!   "Respawns"). Until then nothing else is asked.
//! - While its online status can't be read, a character counts as what ESI
//!   last said, however long that lasts. One last known to be online may have
//!   logged off since: it is still asked for its location, as otherwise all
//!   its jumps would be lost. One last known to be offline, or never asked
//!   with success, isn't. Once ESI says it is offline, that ends, and what
//!   comes after the next login follows a gap.
//!
//! While a logged change is being asked about, the location is asked for
//! before the online status, so that a slow answer to that can't hold it up.
//! And no pause but ESI's own keeps the location or the ship from being asked
//! in the last 10 s of [`LOGGED_CHANGE_LIMIT`] ([`LOGGED_CHANGE_LAST_LOOK`]).
//!
//! For a retry to be on time ESI mustn't be waited for too long, so it has
//! [`FIRST_PATIENCE`] to answer a request that would be retried, and longer
//! for the retry itself. While it is seen to answer slowly, it has longer at
//! the first try too. A ship or online status request that hangs is given up
//! on after [`HURRIED_TIMEOUT`], and no more of them are made in that poll, so
//! that the next location of every character is on time.
//!
//! # Answers
//!
//! Besides the jumps, [`Polled::answers`] has every answer about a location,
//! with when it was asked, whether or not it says anything new. It comes
//! without a ship until the ship has been asked since the character's last
//! change of system. Each answer about the ship reports the last location
//! again, with the ship. An answer is reported even if the poll's next
//! request fails.
//!
//! # Routes
//!
//! Unversioned (`/characters/{id}/location`, no `/latest/`), with the
//! `X-Compatibility-Date` header pinned to [`COMPATIBILITY_DATE`] so a newer
//! ESI keeps answering in the shape this code expects, and Polarized's
//! [`USER_AGENT`](crate::USER_AGENT).

use std::collections::BTreeMap;
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use polarized_core::{SystemId, can_respawn_in};
use reqwest::StatusCode;
use reqwest::header::{ACCEPT, ETAG, EXPIRES, HeaderMap, IF_NONE_MATCH, RETRY_AFTER};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use url::Url;

use crate::characters::{CharacterStatus, Characters};

mod public;

pub use public::{
    Affiliation, Affiliations, Entity, EntityKind, MAX_AFFILIATION_IDS, PublicEsiError,
};

/// The ESI compatibility date every request is pinned to (sent as
/// `X-Compatibility-Date`). The location, online and ship routes have the
/// same shape at every date ESI lists up to this one.
pub const COMPATIBILITY_DATE: &str = "2026-11-19";

/// How often an online character in space is asked where it is: ESI's
/// cache time for the route.
pub const LOCATION_INTERVAL: Duration = Duration::from_secs(5);
/// How often a docked character is asked where it is. Undocking and jumping
/// twice takes longer than this, so no jump is missed.
pub const DOCKED_LOCATION_INTERVAL: Duration = Duration::from_secs(15);
/// How often an online character is asked what it is flying.
pub const SHIP_INTERVAL: Duration = Duration::from_secs(30);
/// How often each character is asked whether it is online: ESI's cache time.
pub const ONLINE_INTERVAL: Duration = Duration::from_secs(60);
/// How long ESI is asked faster after a logged change of system, unless it
/// names the log's system before.
const LOGGED_CHANGE_LIMIT: Duration = Duration::from_secs(30);
/// How long after a logged change a pause that ESI didn't ask for ends at
/// the latest. The rule for a silent ESI (after H7 of #541) only looks at
/// what is asked from then until [`LOGGED_CHANGE_LIMIT`].
const LOGGED_CHANGE_LAST_LOOK: Duration = Duration::from_secs(20);
/// How often a character is asked what it is flying after a logged change:
/// ESI's cache time for the route.
const LOGGED_CHANGE_SHIP_INTERVAL: Duration = Duration::from_secs(5);
/// The ship types a clone wakes up in: the Capsule and the Golden Capsule.
const CAPSULE_TYPE_IDS: [u32; 2] = [670, 33328];
/// How long to wait after a failure that gave no `Retry-After`.
pub const DEFAULT_RETRY: Duration = Duration::from_secs(60);
/// How long after asking for the ship that settles a docked arrival it is
/// asked for once more, if that failed. More than half of
/// [`JUMP_GAP_SLACK`], so there is no time for a third request.
const SHIP_RETRY: Duration = Duration::from_millis(2600);
/// How long after a location request without an answer the location is
/// asked for again: after the first in a row, the second and so on. Then
/// [`DEFAULT_RETRY`]. The first leaves the retry on time (see
/// [`JUMP_GAP_SLACK`]). The ship waits as long after a logged change.
const LOCATION_RETRIES: [Duration; 3] = [
    Duration::from_secs(2),
    Duration::from_secs(8),
    Duration::from_secs(20),
];
/// With more requests than this left unanswered in the last minute, all
/// characters' together, each more pauses all of its character's requests for
/// [`DEFAULT_RETRY`]: ESI is down, and allows 100 errors a minute.
const OUTAGE: usize = 20;
/// How long ESI has to answer a request that is retried early if it
/// doesn't: with a second until the next poll that is soon enough for the
/// retry to be on time.
const FIRST_PATIENCE: Duration = Duration::from_millis(1800);
/// How long ESI has to answer any other request while some character's
/// logged change is being asked about, so that one that hangs doesn't take
/// up the last 10 s of [`LOGGED_CHANGE_LIMIT`]. And how long it has, at any
/// time, to say what an online character flies or whether it still is
/// online, so that the next location is on time (see [`JUMP_GAP_SLACK`]).
const HURRIED_TIMEOUT: Duration = Duration::from_secs(5);
/// How long ESI has to answer any other request.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(10);
/// How late a location may be asked for and still count as following the
/// last one directly. A change of system after a longer gap isn't reported
/// as a jump: the character may have jumped several times since.
pub const JUMP_GAP_SLACK: Duration = Duration::from_secs(5);
/// Polling stops until the error window resets when this few errors are
/// left in it.
pub const ERROR_LIMIT_FLOOR: u32 = 10;

/// Where ESI is.
#[derive(Debug, Clone)]
pub struct EsiConfig {
    /// The root the routes hang off, ending in `/`.
    pub base_url: Url,
}

impl EsiConfig {
    /// The real ESI.
    pub fn eve() -> Self {
        Self {
            base_url: Url::parse("https://esi.evetech.net/").expect("a valid built-in URL"),
        }
    }
}

/// Where a character is and in what, as last polled.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Presence {
    /// What ESI said when it last answered, `false` until then.
    pub online: bool,
    /// The last system ESI reported, `None` until it has been asked.
    pub solar_system_id: Option<u32>,
    /// Docked in a station or structure.
    pub docked: bool,
    pub ship_type_id: Option<u32>,
    pub ship_name: Option<String>,
}

/// A character's system changed between two location answers in a row,
/// with no gap in polling between them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Jump {
    pub character_id: u64,
    pub from: u32,
    pub to: u32,
    /// It woke up docked in a capsule: a pod death, self-destruct or clone
    /// jump, not a way through space (see the module docs).
    pub respawned: bool,
    /// When the location that showed it was asked for. A jump that waited
    /// for the ship is reported later than this.
    pub seen_at: SystemTime,
}

/// Where ESI says a character is.
///
/// The times are those given to [`Poller::poll`], so never later than when
/// ESI was really asked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LocationAnswer {
    pub character_id: u64,
    /// When the location was asked for.
    pub asked_at: SystemTime,
    pub solar_system_id: u32,
    /// Docked in a station or structure.
    pub docked: bool,
    /// What it flies, once that has been asked since ESI first saw the
    /// character in this system.
    pub ship: Option<ShipAnswer>,
}

impl LocationAnswer {
    /// Whether the character, which has just come to this system, respawned
    /// there: clones wake up docked, in a capsule, and in J-space only in
    /// Thera. `None` if that depends on its ship, which isn't known.
    pub fn is_respawn(&self) -> Option<bool> {
        if !self.docked || !can_respawn_in(SystemId(self.solar_system_id)) {
            return Some(false);
        }
        (self.ship).map(|ship| CAPSULE_TYPE_IDS.contains(&ship.type_id))
    }
}

/// What ESI says a character flies.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShipAnswer {
    /// When the ship was asked for.
    pub asked_at: SystemTime,
    pub type_id: u32,
}

/// What one [`Poller::poll`] found.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Polled {
    /// Systems changed, in the order seen.
    pub jumps: Vec<Jump>,
    /// Every answer about a location, in the order they came (see the
    /// module docs).
    pub answers: Vec<LocationAnswer>,
    /// Some character's status or presence changed.
    pub changed: bool,
}

/// Polls ESI for every logged-in character.
///
/// Call [`poll`](Self::poll) often (every second suits); each call asks
/// only for what is due, honouring cache expiry, `Retry-After` and the error
/// limit, and puts trouble in the characters' statuses on [`Characters`]:
/// `Offline`, or `EsiError { retry_at }`.
pub struct Poller {
    config: EsiConfig,
    http: reqwest::Client,
    state: tokio::sync::Mutex<PollState>,
    presence: Mutex<BTreeMap<u64, Seen>>,
    /// The logged changes ESI hasn't confirmed yet, by character ID. Not in
    /// `state`, which is locked for a whole poll, and never held across a
    /// request.
    logged: Mutex<BTreeMap<u64, LoggedChange>>,
}

/// What a character was last seen doing.
struct Seen {
    presence: Presence,
    /// When ESI was asked for the answer to whether it is online.
    asked_online_at: Option<SystemTime>,
}

/// A character's log named a new system.
#[derive(Clone, Copy, PartialEq, Eq)]
struct LoggedChange {
    /// `None` if the log's name for it can't be used.
    to: Option<u32>,
    /// When it was read.
    at: SystemTime,
}

impl LoggedChange {
    /// Whether ESI is still asked about it at `now`. Not by a poll that
    /// began before it.
    fn is_recent(&self, now: SystemTime) -> bool {
        self.at <= now && now < self.at + LOGGED_CHANGE_LIMIT
    }

    /// Whether ESI, asked since, has named the system.
    fn is_named(&self, location: &Cached<Location>) -> bool {
        location.fetched.is_some_and(|f| f >= self.at)
            && (location.value.as_ref()).is_some_and(|l| Some(l.solar_system_id) == self.to)
    }
}

#[derive(Default)]
struct PollState {
    tracks: BTreeMap<u64, Track>,
    health: Health,
}

/// How ESI is doing, for all characters together.
#[derive(Default)]
struct Health {
    /// The error limit is (nearly) used up: nothing is asked before this.
    paused_until: Option<SystemTime>,
    /// When the requests of the last minute were made that got no answer
    /// ([`Failure::NoAnswer`]).
    unanswered: Vec<SystemTime>,
    /// Its last answer took longer than [`FIRST_PATIENCE`].
    slow: bool,
    /// A request of the current poll timed out.
    timed_out: bool,
}

impl Health {
    /// Notes a request made at `now` that got no answer.
    fn went_unanswered(&mut self, now: SystemTime) {
        self.unanswered.retain(|at| now < *at + DEFAULT_RETRY);
        self.unanswered.push(now);
    }

    /// Whether ESI was down when a request last went unanswered.
    fn is_outage(&self) -> bool {
        self.unanswered.len() > OUTAGE
    }
}

/// After a failure, a character or one of its requests is left alone for a
/// while.
#[derive(Clone, Copy)]
struct Pause {
    since: SystemTime,
    until: SystemTime,
    /// ESI said how long, or the character's bucket is empty.
    told: bool,
}

impl Pause {
    /// Whether it is over at `now`. One that ESI didn't ask for makes way
    /// for a [last look](Cached::last_look).
    fn is_over(&self, now: SystemTime, last_look: Option<SystemTime>) -> bool {
        let last_look = last_look.filter(|at| !self.told && self.since < *at);
        now >= last_look.map_or(self.until, |at| at.min(self.until))
    }
}

#[derive(Default)]
struct Track {
    online: Cached<Online>,
    location: Cached<Location>,
    ship: Cached<Ship>,
    /// The ship has been asked since the location last changed system.
    ship_is_current: bool,
    /// A docked arrival in known space or Thera waiting for a ship answer
    /// asked after it, to tell whether it was a respawn, and the time by
    /// which that answer must be asked for it to count.
    unsettled: Option<(Jump, SystemTime)>,
    /// Nothing is asked about the character: ESI said so or refused a
    /// request, the location got no answer, or there is an outage.
    pause: Option<Pause>,
}

struct Cached<T> {
    value: Option<T>,
    etag: Option<String>,
    expires: Option<SystemTime>,
    fetched: Option<SystemTime>,
    /// When it was last asked, answered or not.
    asked: Option<SystemTime>,
    /// How many times in a row it got no answer.
    failures: usize,
    /// After one of those only this waits. Never set for the location, whose
    /// failure pauses the whole character.
    pause: Option<Pause>,
}

impl<T> Default for Cached<T> {
    fn default() -> Self {
        Self {
            value: None,
            etag: None,
            expires: None,
            fetched: None,
            asked: None,
            failures: 0,
            pause: None,
        }
    }
}

impl<T> Cached<T> {
    /// Whether it may be asked again at `now`: it isn't paused, its cache has
    /// expired and at least `interval` has passed since it was last answered.
    fn due(&self, now: SystemTime, interval: Duration) -> bool {
        self.waits_until(now).is_none()
            && self.expires.is_none_or(|e| now >= e)
            && self.fetched.is_none_or(|f| now >= f + interval)
    }

    /// When its own pause ends, if that is after `now`.
    fn waits_until(&self, now: SystemTime) -> Option<SystemTime> {
        self.pause.map(|p| p.until).filter(|until| now < *until)
    }

    /// Has it wait for `wait`, unless `asked`, its request at `now`, went
    /// otherwise than without an answer, or ESI is down: that concerns the
    /// whole character.
    fn wait_alone(
        &mut self,
        asked: Result<bool, Failure>,
        now: SystemTime,
        wait: Duration,
        health: &Health,
    ) -> Result<bool, Failure> {
        match asked {
            Err(Failure::NoAnswer) if !health.is_outage() => {
                self.pause(now, wait);
                Ok(false)
            }
            asked => asked,
        }
    }

    fn pause(&mut self, since: SystemTime, wait: Duration) {
        self.pause = Some(Pause {
            since,
            until: since + wait,
            told: false,
        });
    }

    /// How long to wait after a request without an answer, if it is retried
    /// early.
    fn early_retry(&self) -> Duration {
        let nth = self.failures.saturating_sub(1);
        LOCATION_RETRIES
            .get(nth)
            .map_or(DEFAULT_RETRY, |wait| *wait)
    }

    /// When it must be asked whatever failed before, so that ESI isn't taken
    /// for silent about `change`. `None` once it has been.
    fn last_look(&self, change: LoggedChange) -> Option<SystemTime> {
        let from = change.at + LOGGED_CHANGE_LAST_LOOK;
        if self.asked.is_some_and(|asked| asked >= from) {
            return None;
        }
        Some(self.expires.map_or(from, |e| e.max(from)))
    }

    /// Ends its own pause at `now` if the [last look](Self::last_look) is due.
    /// If that fails, it is retried like a first time.
    fn take_last_look(&mut self, now: SystemTime, change: LoggedChange) {
        let last_look = self.last_look(change);
        if self.waits_until(now).is_some() && self.pause.is_some_and(|p| p.is_over(now, last_look))
        {
            self.pause = None;
            self.failures = 0;
        }
    }

    /// Whether, at `now`, it was last asked on time: no more than
    /// [`JUMP_GAP_SLACK`] after it was next due. Otherwise polling had a gap
    /// (a pause, a failure, the character offline, the machine asleep) and
    /// the old value may be several changes behind.
    fn on_time(&self, now: SystemTime, interval: Duration) -> bool {
        let Some(fetched) = self.fetched else {
            return false;
        };
        let next_due = (fetched + interval).max(self.expires.unwrap_or(fetched));
        now <= next_due + JUMP_GAP_SLACK
    }
}

#[derive(Debug, Clone, Deserialize)]
struct Online {
    online: bool,
}

#[derive(Debug, Clone, Deserialize)]
struct Location {
    solar_system_id: u32,
    station_id: Option<u64>,
    structure_id: Option<u64>,
}

impl Location {
    fn docked(&self) -> bool {
        self.station_id.is_some() || self.structure_id.is_some()
    }
}

#[derive(Debug, Clone, Deserialize)]
struct Ship {
    ship_type_id: u32,
    ship_name: String,
}

/// Why a character's poll stopped.
enum Failure {
    /// The access token couldn't be had; [`Characters`] set the status.
    Token,
    /// 420: the error limit is used up, for every character.
    ErrorLimited(Duration),
    /// 429: this character's bucket is empty. Or anything else with a
    /// `Retry-After`.
    ToldToWait(Duration),
    /// A server error, or no usable answer at all, and no word on how long
    /// to wait. Ends the poll only for the location or during an outage (see
    /// [`Cached::wait_alone`]).
    NoAnswer,
    /// ESI refused the request: try this character again later.
    Refused,
}

impl Poller {
    pub fn new(config: EsiConfig) -> Self {
        let http = crate::http_client(REQUEST_TIMEOUT);
        Self {
            config,
            http,
            state: tokio::sync::Mutex::new(PollState::default()),
            presence: Mutex::new(BTreeMap::new()),
            logged: Mutex::new(BTreeMap::new()),
        }
    }

    /// What `character_id` was last seen doing, if it has been polled.
    pub fn presence(&self, character_id: u64) -> Option<Presence> {
        let seen = self.lock_presence();
        seen.get(&character_id).map(|seen| seen.presence.clone())
    }

    /// When ESI was asked for its last answer to whether `character_id` is
    /// online, the one in its [`presence`](Self::presence).
    pub fn asked_online_at(&self, character_id: u64) -> Option<SystemTime> {
        self.lock_presence().get(&character_id)?.asked_online_at
    }

    /// Forgets what `character_id` was last seen doing, so it is asked
    /// afresh and has no [`presence`](Self::presence) until then.
    pub async fn forget(&self, character_id: u64) {
        self.state.lock().await.tracks.remove(&character_id);
        self.lock_presence().remove(&character_id);
    }

    /// The character's log named `system` as its new system, which was read
    /// at `at`. From then on polls ask for its location and ship as soon as
    /// their caches allow (see the module docs). `system` is `None` if the
    /// name can't be used.
    ///
    /// Never waits for a poll that is under way (R1 of #541).
    pub fn ask_soon(&self, character_id: u64, system: Option<u32>, at: SystemTime) {
        let mut logged = self.lock_logged();
        // Named again while ESI is still being asked about it: no change.
        let is_known = logged
            .get(&character_id)
            .is_some_and(|change| system.is_some() && change.to == system && change.is_recent(at));
        if !is_known {
            logged.insert(character_id, LoggedChange { to: system, at });
        }
    }

    /// Asks ESI whatever is due at `now` for every character in
    /// `characters`, one character after another, and reports the jumps
    /// seen. Characters whose login has expired, or that are waiting for a
    /// retry, are skipped.
    pub async fn poll(&self, characters: &Characters, now: SystemTime) -> Polled {
        let list = characters.list();
        let mut state = self.state.lock().await;
        let PollState { tracks, health } = &mut *state;
        let mut polled = Polled::default();
        tracks.retain(|id, _| list.iter().any(|c| c.id == *id));
        self.lock_presence()
            .retain(|id, _| list.iter().any(|c| c.id == *id));
        self.lock_logged()
            .retain(|id, _| list.iter().any(|c| c.id == *id));
        if health.paused_until.is_some_and(|until| now < until) {
            return polled;
        }
        health.paused_until = None;
        health.timed_out = false;

        for character in &list {
            let id = character.id;
            let track = tracks.entry(id).or_default();
            match (character.status, track.pause) {
                (CharacterStatus::TokenExpired, _) => continue,
                (_, Some(pause)) => {
                    let logged = self.logged_change(id, now);
                    if !pause.is_over(now, logged.and_then(|c| track.location.last_look(c))) {
                        continue;
                    }
                    if now < pause.until {
                        // A look before its time gets a retry of its own.
                        track.location.failures = 0;
                    }
                }
                // No access token could be had, unless it is the status of a
                // request that waits alone.
                (CharacterStatus::EsiError { retry_at }, None)
                    if retry_at > millis(now)
                        && track.retry_at(now).map(millis) != Some(retry_at) =>
                {
                    continue;
                }
                _ => {}
            }
            track.pause = None;
            let result = self
                .poll_one(characters, id, track, now, health, &mut polled)
                .await;
            let status = match result {
                Ok(()) => {
                    let presence = track.presence();
                    let online = presence.online;
                    if track.online.value.is_some() {
                        let seen = Seen {
                            presence: presence.clone(),
                            asked_online_at: track.online.fetched,
                        };
                        let before = self.lock_presence().insert(id, seen);
                        polled.changed |= before.is_none_or(|seen| seen.presence != presence);
                    }
                    match track.retry_at(now) {
                        Some(retry_at) => CharacterStatus::EsiError {
                            retry_at: millis(retry_at),
                        },
                        None if online => CharacterStatus::Ok,
                        None => CharacterStatus::Offline,
                    }
                }
                Err(Failure::Token) => {
                    polled.changed = true;
                    continue;
                }
                Err(Failure::ToldToWait(wait)) => track.pause(now, wait, true),
                Err(Failure::Refused) => track.pause(now, DEFAULT_RETRY, false),
                Err(Failure::NoAnswer) => {
                    let wait = if health.is_outage() {
                        DEFAULT_RETRY
                    } else {
                        track.location.early_retry()
                    };
                    track.pause(now, wait, false)
                }
                Err(Failure::ErrorLimited(wait)) => {
                    let retry_at = now + wait;
                    health.paused_until = Some(retry_at);
                    for c in &list {
                        polled.changed |= characters.set_polled_status(
                            c.id,
                            CharacterStatus::EsiError {
                                retry_at: millis(retry_at),
                            },
                        );
                    }
                    break;
                }
            };
            polled.changed |= characters.set_polled_status(id, status);
            if health.paused_until.is_some() {
                // Few errors left: stop before using them up.
                break;
            }
        }
        polled
    }

    /// Asks what is due for one character. Adds its jumps, if it moved, and
    /// what ESI says about its location to `polled` as they are found, so
    /// they are kept even if a later request fails.
    async fn poll_one(
        &self,
        characters: &Characters,
        id: u64,
        track: &mut Track,
        now: SystemTime,
        health: &mut Health,
        polled: &mut Polled,
    ) -> Result<(), Failure> {
        if track.awaits_ship(now) {
            return Ok(());
        }
        // One request that hangs is enough for a poll: what doesn't decide
        // whether the location can be asked is left for the next.
        let online_due =
            track.online.due(now, ONLINE_INTERVAL) && !(track.is_online() && health.timed_out);
        // ESI may say "offline" for a minute after the character logged in.
        let logged = self.logged_change(id, now);
        if !online_due && !track.is_online() && logged.is_none() {
            return Ok(());
        }
        let token = characters
            .access_token(id)
            .await
            .map_err(|_| Failure::Token)?;
        let mut ask = Ask {
            poller: self,
            id,
            token: token.secret(),
            now,
            health,
            after_logged_change: logged.is_some(),
            hurry: self.lock_logged().values().any(|c| c.is_recent(now)),
            answers: &mut polled.answers,
        };
        if track.is_online() || logged.is_some() {
            // First, as the ship mustn't be read late.
            polled.jumps.extend(track.settle(&mut ask).await?);
            if track.awaits_ship(now) {
                return Ok(());
            }
        }
        // After a logged change the online status has to wait: without it
        // the location can still be asked for.
        if online_due && logged.is_none() {
            track.ask_online(&mut ask).await?;
        }
        if !track.is_online() && logged.is_none() {
            return Ok(());
        }
        let docked = track.location.value.as_ref().is_some_and(Location::docked);
        let interval = if docked {
            DOCKED_LOCATION_INTERVAL
        } else {
            LOCATION_INTERVAL
        };
        let pace = match logged {
            Some(change) if !change.is_named(&track.location) => LOCATION_INTERVAL,
            _ => interval,
        };
        if track.location.due(now, pace) {
            // After a gap the old system is no starting point: the new one
            // is the start for the next jump.
            let before = track
                .location
                .value
                .as_ref()
                .filter(|_| track.location.on_time(now, interval))
                .map(|l| l.solar_system_id);
            track.ask_location(&mut ask).await?;
            let after = track.answer(id);
            if let (Some(from), Some(after)) = (before, after)
                && from != after.solar_system_id
            {
                let jump = Jump {
                    character_id: id,
                    from,
                    to: after.solar_system_id,
                    respawned: false,
                    seen_at: now,
                };
                if after.is_respawn().is_none() {
                    // The arrival needs the ship now, whatever failed before.
                    track.ship.pause = None;
                    let askable = track.ship.expires.map_or(now, |e| e.max(now));
                    track.unsettled = Some((jump, askable + JUMP_GAP_SLACK));
                    polled.jumps.extend(track.settle(&mut ask).await?);
                    if track.awaits_ship(now) {
                        return Ok(());
                    }
                } else {
                    polled.jumps.push(jump);
                }
            }
        }
        if let Some(change) = logged {
            track.ship.take_last_look(now, change);
        }
        let pace = logged.map_or(SHIP_INTERVAL, |_| LOGGED_CHANGE_SHIP_INTERVAL);
        if track.ship.due(now, pace) && !ask.health.timed_out {
            let timeout = ask.brief_patience(ask.after_logged_change, track.ship.failures);
            let asked = track.ask_ship(&mut ask, timeout).await;
            let wait = track.ship_retry(ask.after_logged_change);
            track.ship.wait_alone(asked, now, wait, ask.health)?;
        }
        if let Some(change) = logged
            && change.is_named(&track.location)
            && track.ship_is_current
            && track.ship.fetched.is_some_and(|f| f >= change.at)
        {
            // Unless another change was logged meanwhile.
            let mut logged = self.lock_logged();
            if logged.get(&id) == Some(&change) {
                logged.remove(&id);
            }
        }
        if online_due && logged.is_some() {
            track.ask_online(&mut ask).await?;
        }
        Ok(())
    }

    /// The logged change of `id` that ESI is still asked about at `now`.
    fn logged_change(&self, id: u64, now: SystemTime) -> Option<LoggedChange> {
        let logged = self.lock_logged().get(&id).copied();
        logged.filter(|change| change.is_recent(now))
    }

    fn lock_logged(&self) -> MutexGuard<'_, BTreeMap<u64, LoggedChange>> {
        self.logged.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn lock_presence(&self) -> MutexGuard<'_, BTreeMap<u64, Seen>> {
        self.presence.lock().unwrap_or_else(|e| e.into_inner())
    }
}

impl Track {
    /// Leaves the character alone for `wait` from `since`, as ESI `told` us
    /// or not. Returns the status that says so.
    fn pause(&mut self, since: SystemTime, wait: Duration, told: bool) -> CharacterStatus {
        let until = since + wait;
        self.pause = Some(Pause { since, until, told });
        CharacterStatus::EsiError {
            retry_at: millis(until),
        }
    }

    /// When the first of the requests that wait alone is made again, if that
    /// is after `now`. The ship is only asked for while the character is
    /// online.
    fn retry_at(&self, now: SystemTime) -> Option<SystemTime> {
        let ship = self.ship.waits_until(now).filter(|_| self.is_online());
        self.online.waits_until(now).into_iter().chain(ship).min()
    }

    /// Whether the character counts as online: ESI said so when it last
    /// answered, however long ago that was.
    fn is_online(&self) -> bool {
        self.online.value.as_ref().is_some_and(|o| o.online)
    }

    /// Whether at `now` a docked arrival waits for the ship to be retried.
    /// Nothing else is asked until then: it could hold the retry up, and a
    /// location might show the next jump before this one is settled.
    fn awaits_ship(&self, now: SystemTime) -> bool {
        self.unsettled.is_some() && self.ship.waits_until(now).is_some()
    }

    /// How long the ship waits after a request without an answer.
    fn ship_retry(&self, after_logged_change: bool) -> Duration {
        if after_logged_change {
            self.ship.early_retry()
        } else {
            DEFAULT_RETRY
        }
    }

    /// Asks whether the character is online. If it gets no answer only that
    /// waits.
    async fn ask_online(&mut self, ask: &mut Ask<'_>) -> Result<(), Failure> {
        let timeout = if self.is_online() {
            ask.brief_patience(false, self.online.failures)
        } else {
            ask.patience(false, self.online.failures)
        };
        let asked = ask.fetch("online", &mut self.online, timeout).await;
        (self.online).wait_alone(asked, ask.now, DEFAULT_RETRY, ask.health)?;
        Ok(())
    }

    /// Asks for the location and reports the answer.
    async fn ask_location(&mut self, ask: &mut Ask<'_>) -> Result<(), Failure> {
        let system = |t: &Self| t.location.value.as_ref().map(|l| l.solar_system_id);
        let before = system(self);
        let timeout = ask.patience(true, self.location.failures);
        if ask.fetch("location", &mut self.location, timeout).await? {
            self.ship_is_current &= system(self) == before;
            ask.answers.extend(self.answer(ask.id));
        }
        Ok(())
    }

    /// Asks for the ship and reports the last location answer again with
    /// it. Returns whether it asked, as [`Ask::fetch`] does.
    async fn ask_ship(&mut self, ask: &mut Ask<'_>, timeout: Duration) -> Result<bool, Failure> {
        let asked = ask.fetch("ship", &mut self.ship, timeout).await?;
        if asked {
            self.ship_is_current = true;
            ask.answers.extend(self.answer(ask.id));
        }
        Ok(asked)
    }

    /// ESI's last answer about where `character_id`, this character, is.
    fn answer(&self, character_id: u64) -> Option<LocationAnswer> {
        let location = self.location.value.as_ref()?;
        let ship = self.ship.value.as_ref().filter(|_| self.ship_is_current);
        Some(LocationAnswer {
            character_id,
            asked_at: self.location.fetched?,
            solar_system_id: location.solar_system_id,
            docked: location.docked(),
            ship: ship.zip(self.ship.fetched).map(|(s, asked_at)| ShipAnswer {
                asked_at,
                type_id: s.ship_type_id,
            }),
        })
    }

    /// Settles the [`unsettled`](Self::unsettled) jump, if any, by asking
    /// for the ship, once its cache has expired so the answer can't be from
    /// before the change of system. Returns the jump, flagged as a respawn
    /// if the character is in a capsule. If the ship couldn't be asked on
    /// time (a failure, a pause, the character offline), a later answer says
    /// nothing about the change, which is then dropped like any change of
    /// system after a gap in polling. After a first request without an
    /// answer there is time for one more.
    async fn settle(&mut self, ask: &mut Ask<'_>) -> Result<Option<Jump>, Failure> {
        let Some((jump, deadline)) = self.unsettled else {
            return Ok(None);
        };
        if ask.now > deadline {
            self.unsettled = None;
            return Ok(None);
        }
        if !self.ship.due(ask.now, Duration::ZERO) {
            return Ok(None);
        }
        // Never true for the retry itself: see SHIP_RETRY.
        let can_retry = ask.now + SHIP_RETRY <= deadline;
        let timeout = if can_retry {
            FIRST_PATIENCE
        } else {
            ask.patience(false, self.ship.failures)
        };
        let asked = self.ask_ship(ask, timeout).await;
        if let Err(Failure::NoAnswer) = asked {
            if can_retry {
                self.ship.pause(ask.now, SHIP_RETRY);
                return Ok(None);
            }
            self.unsettled = None;
        }
        let wait = self.ship_retry(ask.after_logged_change);
        if !self.ship.wait_alone(asked, ask.now, wait, ask.health)? {
            return Ok(None);
        }
        self.unsettled = None;
        let respawned = self.answer(ask.id).and_then(|a| a.is_respawn()) == Some(true);
        Ok(Some(Jump { respawned, ..jump }))
    }

    fn presence(&self) -> Presence {
        let location = self.location.value.as_ref();
        let ship = self.ship.value.as_ref();
        Presence {
            online: self.is_online(),
            solar_system_id: location.map(|l| l.solar_system_id),
            docked: location.is_some_and(Location::docked),
            ship_type_id: ship.map(|s| s.ship_type_id),
            ship_name: ship.map(|s| s.ship_name.clone()),
        }
    }
}

/// One character's requests within a poll.
struct Ask<'a> {
    poller: &'a Poller,
    id: u64,
    token: &'a str,
    now: SystemTime,
    health: &'a mut Health,
    /// The character's log named a new system, so the ship is retried early
    /// too.
    after_logged_change: bool,
    /// Some character's log did.
    hurry: bool,
    /// Where answers about the location are reported.
    answers: &'a mut Vec<LocationAnswer>,
}

impl Ask<'_> {
    /// How long ESI has to answer the next request, which got no answer the
    /// last `failures` times and is `retried` early or not.
    ///
    /// An ESI that is slow gets its time at the first try too, or half of
    /// all requests would fail. But once one has timed out, the other
    /// characters don't wait as long again.
    fn patience(&self, retried: bool, failures: usize) -> Duration {
        let first = failures == 0 && !self.health.slow;
        if retried && (first || self.health.timed_out) {
            FIRST_PATIENCE
        } else if self.hurry {
            HURRIED_TIMEOUT
        } else {
            REQUEST_TIMEOUT
        }
    }

    /// As [`patience`](Self::patience), for a request that mustn't hold up
    /// the next one for the location: that would leave a gap in polling.
    fn brief_patience(&self, retried: bool, failures: usize) -> Duration {
        self.patience(retried, failures).min(HURRIED_TIMEOUT)
    }

    /// Asks `/characters/{id}/{route}` and updates `cached`. Returns
    /// whether it asked: not when few errors are left.
    async fn fetch<T: DeserializeOwned>(
        &mut self,
        route: &str,
        cached: &mut Cached<T>,
        timeout: Duration,
    ) -> Result<bool, Failure> {
        if self.health.paused_until.is_some() {
            // Few errors left: ask again once the window resets.
            return Ok(false);
        }
        cached.asked = Some(self.now);
        let asked = self.request(route, cached, timeout).await;
        match asked {
            Ok(()) => {
                cached.failures = 0;
                cached.pause = None;
            }
            Err(Failure::NoAnswer) => {
                cached.failures += 1;
                self.health.went_unanswered(self.now);
            }
            Err(_) => {}
        }
        asked.map(|()| true)
    }

    /// The request of [`fetch`](Self::fetch).
    async fn request<T: DeserializeOwned>(
        &mut self,
        route: &str,
        cached: &mut Cached<T>,
        timeout: Duration,
    ) -> Result<(), Failure> {
        let url = self
            .poller
            .config
            .base_url
            .join(&format!("characters/{}/{route}", self.id))
            .expect("a valid route");
        let mut request = self
            .poller
            .http
            .get(url)
            .timeout(timeout)
            .bearer_auth(self.token)
            .header("X-Compatibility-Date", COMPATIBILITY_DATE)
            .header(ACCEPT, "application/json");
        if let Some(etag) = &cached.etag {
            request = request.header(IF_NONE_MATCH, etag);
        }
        let asked = Instant::now();
        let response = request.send().await.map_err(|e| self.no_answer(&e))?;
        let status = response.status();
        let headers = response.headers().clone();
        self.note_error_limit(&headers);
        match status {
            StatusCode::NOT_MODIFIED => {}
            s if s.is_success() => {
                let value = response.json::<T>().await.map_err(|e| self.no_answer(&e))?;
                cached.value = Some(value);
                cached.etag = header(&headers, ETAG).map(str::to_string);
            }
            s if s.as_u16() == 420 => {
                let wait = seconds(&headers, RETRY_AFTER.as_str())
                    .or_else(|| seconds(&headers, "x-esi-error-limit-reset"))
                    .unwrap_or(DEFAULT_RETRY);
                return Err(Failure::ErrorLimited(wait));
            }
            StatusCode::TOO_MANY_REQUESTS => {
                let wait = seconds(&headers, RETRY_AFTER.as_str()).unwrap_or(DEFAULT_RETRY);
                return Err(Failure::ToldToWait(wait));
            }
            s => {
                return Err(match seconds(&headers, RETRY_AFTER.as_str()) {
                    Some(wait) => Failure::ToldToWait(wait),
                    None if s.is_server_error() => Failure::NoAnswer,
                    None => Failure::Refused,
                });
            }
        }
        self.health.slow = asked.elapsed() > FIRST_PATIENCE;
        cached.fetched = Some(self.now);
        cached.expires = cache_time(&headers).map(|t| self.now + t);
        Ok(())
    }

    fn no_answer(&mut self, e: &reqwest::Error) -> Failure {
        self.health.timed_out |= e.is_timeout();
        Failure::NoAnswer
    }

    /// Pauses all polling until the error window resets when few errors are
    /// left in it.
    fn note_error_limit(&mut self, headers: &HeaderMap) {
        let remain =
            header(headers, "x-esi-error-limit-remain").and_then(|v| v.parse::<u32>().ok());
        if remain.is_some_and(|r| r <= ERROR_LIMIT_FLOOR) {
            let reset = seconds(headers, "x-esi-error-limit-reset").unwrap_or(DEFAULT_RETRY);
            self.health.paused_until = Some(self.now + reset);
        }
    }
}

fn header(headers: &HeaderMap, name: impl reqwest::header::AsHeaderName) -> Option<&str> {
    headers.get(name)?.to_str().ok().map(str::trim)
}

/// A header holding whole seconds, such as `Retry-After`.
fn seconds(headers: &HeaderMap, name: &str) -> Option<Duration> {
    header(headers, name)?.parse().ok().map(Duration::from_secs)
}

/// How long the answer stays cached: `Expires - Date`, so a wrong local
/// clock doesn't matter.
fn cache_time(headers: &HeaderMap) -> Option<Duration> {
    let date = httpdate::parse_http_date(header(headers, "date")?).ok()?;
    let expires = httpdate::parse_http_date(header(headers, EXPIRES)?).ok()?;
    expires.duration_since(date).ok()
}

/// `time` as Unix milliseconds.
fn millis(time: SystemTime) -> i64 {
    time.duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
}
