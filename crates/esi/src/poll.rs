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
//! Early retries (see "Failures") follow a request without an answer. A 5xx
//! was free. If ESI's answers come too late but still count, every other
//! request may be a retry, which makes at most 30 requests a minute at the
//! faster pace: 60 tokens (900 per 15 minutes).
//!
//! Failures also count against the error limit, which all characters share.
//! So after more than 20 unanswered requests in a minute ([`OUTAGE`])
//! nothing is retried early, and in an outage each character soon fails
//! once a minute, plus once per logged change.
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
//! any gap in polling: by then the pilot may have boarded another ship.
//!
//! After a server error or a request that gets no answer the ship is asked
//! once more after [`SHIP_RETRY`], if that is on time.
//!
//! ESI can't tell a respawn from a pilot in a capsule who jumps into known
//! space or Thera and docks within one location poll: that is flagged as a
//! respawn too (#274).
//!
//! # Logged changes
//!
//! When a character's Local chat log names a new system, the caller says so
//! with [`Poller::ask_soon`]. ESI is then asked for the character's location
//! and ship as soon as their caches have expired, even if it is docked or
//! shown offline, which can be 60 s out of date (rule E2 of #541). That ends
//! once ESI, asked since the change was read, has named the system and then
//! the ship, or after [`LOGGED_CHANGE_LIMIT`]. An answer asked for earlier
//! doesn't count, such as that of a poll under way when the log was read: it
//! may be from an earlier visit.
//!
//! Only the intervals change: 420 and 429 pauses, `Retry-After` and the error
//! limit hold as always, as does what counts as a gap in polling.
//!
//! # Failures
//!
//! A failure pauses all polling for the character: for as long as ESI says,
//! otherwise for [`DEFAULT_RETRY`]. That is a gap, which loses a jump, and
//! makes ESI look silent about a logged one. So after a server error, a
//! timeout or a failed connection some requests are retried early:
//!
//! - the location, after pauses that grow to [`DEFAULT_RETRY`] while it keeps
//!   failing ([`LOCATION_RETRIES`]). The first retry is on time by the rule
//!   for gaps, which is as always.
//! - any request while a logged change is being asked about, after the same
//!   pauses. The location is then asked for before the online status, so that
//!   a failure of that can't hold it up. And no pause but ESI's own keeps it
//!   from being asked in the last 10 s of [`LOGGED_CHANGE_LIMIT`]
//!   ([`LOGGED_CHANGE_LAST_LOOK`]).
//! - the ship that settles a docked arrival, once (see "Respawns").
//!
//! For a retry to be on time ESI mustn't be waited for too long, so it has
//! [`FIRST_PATIENCE`] to answer a request that would be retried, and longer
//! for the retry itself. While it is seen to answer slowly, it has longer at
//! the first try too.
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
pub const CAPSULE_TYPE_IDS: [u32; 2] = [670, 33328];
/// How long to wait after a failure that gave no `Retry-After`.
pub const DEFAULT_RETRY: Duration = Duration::from_secs(60);
/// How long after asking for the ship that settles a docked arrival it is
/// asked for once more, if that failed. More than half of
/// [`JUMP_GAP_SLACK`], so there is no time for a third request.
const SHIP_RETRY: Duration = Duration::from_millis(2600);
/// How long after a location request without an answer the location is
/// asked for again: after the first in a row, the second and so on. Then
/// [`DEFAULT_RETRY`]. The first leaves the retry on time (see
/// [`JUMP_GAP_SLACK`]).
const LOCATION_RETRIES: [Duration; 3] = [
    Duration::from_secs(2),
    Duration::from_secs(8),
    Duration::from_secs(20),
];
/// With more requests than this left unanswered in the last minute, all
/// characters' together, nothing is retried early: ESI is down, and allows
/// 100 errors a minute.
const OUTAGE: usize = 20;
/// How long ESI has to answer a request that is retried early if it
/// doesn't: with a second until the next poll that is soon enough for the
/// retry to be on time.
const FIRST_PATIENCE: Duration = Duration::from_millis(1800);
/// How long ESI has to answer any other request while some character's
/// logged change is being asked about, so that one that hangs doesn't take
/// up the last 10 s of [`LOGGED_CHANGE_LIMIT`].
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
    presence: Mutex<BTreeMap<u64, Presence>>,
    /// The logged changes ESI hasn't confirmed yet, by character ID. Not in
    /// `state`, which is locked for a whole poll, and never held across a
    /// request.
    logged: Mutex<BTreeMap<u64, LoggedChange>>,
}

/// A character's log named a new system.
#[derive(Clone, Copy, PartialEq, Eq)]
struct LoggedChange {
    to: u32,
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
            && (location.value.as_ref()).is_some_and(|l| l.solar_system_id == self.to)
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
    /// ([`Failure::NoAnswer`] and the like).
    unanswered: Vec<SystemTime>,
    /// Its last answer took longer than [`FIRST_PATIENCE`].
    slow: bool,
    /// A request of the current poll timed out.
    timed_out: bool,
}

impl Health {
    /// Notes a request made at `now` that got no answer. Returns whether
    /// another may be made early: not during an outage.
    fn went_unanswered(&mut self, now: SystemTime) -> bool {
        self.unanswered.retain(|at| now < *at + DEFAULT_RETRY);
        self.unanswered.push(now);
        self.unanswered.len() <= OUTAGE
    }
}

/// After a failure, a character is left alone for a while.
#[derive(Clone, Copy)]
struct Pause {
    since: SystemTime,
    until: SystemTime,
    /// ESI said how long, or the character's bucket is empty.
    told: bool,
}

impl Pause {
    /// Whether it is over at `now`. One that ESI didn't ask for makes way
    /// for a [last look](Track::last_look).
    fn is_over(&self, now: SystemTime, last_look: Option<SystemTime>) -> bool {
        let last_look = last_look.filter(|at| !self.told && self.since < *at);
        now >= last_look.map_or(self.until, |at| at.min(self.until))
    }
}

#[derive(Default)]
struct Track {
    online: Cached<Online>,
    location: Cached<Location>,
    /// When the location was last asked for, answered or not.
    location_asked: Option<SystemTime>,
    ship: Cached<Ship>,
    /// The ship has been asked since the location last changed system.
    ship_is_current: bool,
    /// A docked arrival in known space or Thera waiting for a ship answer
    /// asked after it, to tell whether it was a respawn, and the time by
    /// which that answer must be asked for it to count.
    unsettled: Option<(Jump, SystemTime)>,
    /// After a 429 or a failure, this character waits.
    pause: Option<Pause>,
    /// How many polls in a row have failed for want of an answer.
    failures: usize,
}

struct Cached<T> {
    value: Option<T>,
    etag: Option<String>,
    expires: Option<SystemTime>,
    fetched: Option<SystemTime>,
}

impl<T> Default for Cached<T> {
    fn default() -> Self {
        Self {
            value: None,
            etag: None,
            expires: None,
            fetched: None,
        }
    }
}

impl<T> Cached<T> {
    /// Whether it may be asked again at `now`: its cache has expired and at
    /// least `interval` has passed since it was last asked.
    fn due(&self, now: SystemTime, interval: Duration) -> bool {
        self.expires.is_none_or(|e| now >= e) && self.fetched.is_none_or(|f| now >= f + interval)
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
    /// to wait.
    NoAnswer,
    /// [`NoAnswer`](Self::NoAnswer) to where the character is.
    NoLocation,
    /// [`NoAnswer`](Self::NoAnswer) to what the character flies, with time
    /// to ask once more and settle a docked arrival.
    NoShip,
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
        self.lock_presence().get(&character_id).cloned()
    }

    /// Forgets what `character_id` was last seen doing, so it is asked
    /// afresh and has no [`presence`](Self::presence) until then.
    pub async fn forget(&self, character_id: u64) {
        self.state.lock().await.tracks.remove(&character_id);
        self.lock_presence().remove(&character_id);
    }

    /// The character's log named `system` as its new system, which was read
    /// at `at`. From then on polls ask for its location and ship as soon as
    /// their caches allow (see the module docs).
    ///
    /// Never waits for a poll that is under way (R1 of #541).
    pub fn ask_soon(&self, character_id: u64, system: u32, at: SystemTime) {
        let mut logged = self.lock_logged();
        // Named again while ESI is still being asked about it: no change.
        if logged
            .get(&character_id)
            .is_none_or(|change| change.to != system || !change.is_recent(at))
        {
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
                    if !pause.is_over(now, logged.and_then(|c| track.last_look(c))) {
                        continue;
                    }
                    if now < pause.until {
                        // A look before its time gets a retry of its own.
                        track.failures = 0;
                    }
                }
                // No access token could be had.
                (CharacterStatus::EsiError { retry_at }, None) if retry_at > millis(now) => {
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
                    track.failures = 0;
                    let presence = track.presence();
                    let mut all = self.lock_presence();
                    if all.get(&id) != Some(&presence) {
                        all.insert(id, presence.clone());
                        polled.changed = true;
                    }
                    if presence.online {
                        CharacterStatus::Ok
                    } else {
                        CharacterStatus::Offline
                    }
                }
                Err(Failure::Token) => {
                    polled.changed = true;
                    continue;
                }
                Err(Failure::ToldToWait(wait)) => track.pause(now, wait, true),
                Err(Failure::Refused) => track.pause(now, DEFAULT_RETRY, false),
                Err(failure @ (Failure::NoAnswer | Failure::NoLocation | Failure::NoShip)) => {
                    let may_retry = health.went_unanswered(now);
                    let location_waits = matches!(failure, Failure::NoLocation)
                        || self.logged_change(id, now).is_some();
                    let wait = match failure {
                        Failure::NoShip => SHIP_RETRY,
                        _ if may_retry && location_waits => (LOCATION_RETRIES.get(track.failures))
                            .map_or(DEFAULT_RETRY, |wait| *wait),
                        _ => DEFAULT_RETRY,
                    };
                    track.failures += 1;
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
        let online_due = track.online.due(now, ONLINE_INTERVAL);
        let is_online = |track: &Track| track.online.value.as_ref().is_some_and(|o| o.online);
        // ESI may say "offline" for a minute after the character logged in.
        let logged = self.logged_change(id, now);
        if !online_due && !is_online(track) && logged.is_none() {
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
            first_try: track.failures == 0,
            pace: logged.is_some(),
            hurry: self.lock_logged().values().any(|c| c.is_recent(now)),
            answers: &mut polled.answers,
        };
        // After a logged change the online status has to wait: without it
        // the location can still be asked for.
        if online_due && logged.is_none() {
            track.ask_online(&mut ask).await?;
        }
        if !is_online(track) && logged.is_none() {
            return Ok(());
        }
        polled.jumps.extend(track.settle(&mut ask).await?);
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
            let after = track.location.value.as_ref();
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
                if after.docked() && can_respawn_in(SystemId(after.solar_system_id)) {
                    let askable = track.ship.expires.map_or(now, |e| e.max(now));
                    track.unsettled = Some((jump, askable + JUMP_GAP_SLACK));
                    polled.jumps.extend(track.settle(&mut ask).await?);
                } else {
                    polled.jumps.push(jump);
                }
            }
        }
        let pace = logged.map_or(SHIP_INTERVAL, |_| LOGGED_CHANGE_SHIP_INTERVAL);
        if track.ship.due(now, pace) {
            let timeout = ask.patience(ask.pace);
            track.ask_ship(&mut ask, timeout).await?;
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

    fn lock_presence(&self) -> MutexGuard<'_, BTreeMap<u64, Presence>> {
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

    /// When the location must be asked for whatever failed before, so that
    /// ESI isn't taken for silent about `change`. `None` once it has been.
    fn last_look(&self, change: LoggedChange) -> Option<SystemTime> {
        let from = change.at + LOGGED_CHANGE_LAST_LOOK;
        if self.location_asked.is_some_and(|asked| asked >= from) {
            return None;
        }
        Some(self.location.expires.map_or(from, |e| e.max(from)))
    }

    /// Asks whether the character is online. Returns whether it asked, as
    /// [`Ask::fetch`] does.
    async fn ask_online(&mut self, ask: &mut Ask<'_>) -> Result<bool, Failure> {
        let timeout = ask.patience(ask.pace);
        ask.fetch("online", &mut self.online, timeout).await
    }

    /// Asks for the location and reports the answer. Returns whether it
    /// asked, as [`Ask::fetch`] does.
    async fn ask_location(&mut self, ask: &mut Ask<'_>) -> Result<bool, Failure> {
        let system = |t: &Self| t.location.value.as_ref().map(|l| l.solar_system_id);
        let before = system(self);
        let timeout = ask.patience(true);
        self.location_asked = Some(ask.now);
        let asked = ask.fetch("location", &mut self.location, timeout).await;
        let asked = asked.map_err(|failure| match failure {
            Failure::NoAnswer => Failure::NoLocation,
            failure => failure,
        })?;
        if asked {
            self.ship_is_current &= system(self) == before;
            ask.answers.extend(self.answer(ask.id));
        }
        Ok(asked)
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
            ask.patience(false)
        };
        let asked = self.ask_ship(ask, timeout).await;
        let asked = asked.map_err(|failure| match failure {
            Failure::NoAnswer if can_retry => Failure::NoShip,
            failure => failure,
        })?;
        if !asked {
            return Ok(None);
        }
        self.unsettled = None;
        let respawned = self
            .ship
            .value
            .as_ref()
            .is_some_and(|s| CAPSULE_TYPE_IDS.contains(&s.ship_type_id));
        Ok(Some(Jump { respawned, ..jump }))
    }

    fn presence(&self) -> Presence {
        let location = self.location.value.as_ref();
        let ship = self.ship.value.as_ref();
        Presence {
            online: self.online.value.as_ref().is_some_and(|o| o.online),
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
    /// The last poll of the character didn't fail for want of an answer.
    first_try: bool,
    /// The character's log named a new system, so whatever fails is retried
    /// early.
    pace: bool,
    /// Some character's log did.
    hurry: bool,
    /// Where answers about the location are reported.
    answers: &'a mut Vec<LocationAnswer>,
}

impl Ask<'_> {
    /// How long ESI has to answer the next request, which is `retried`
    /// early or not.
    ///
    /// An ESI that is slow gets its time at the first try too, or half of
    /// all requests would fail. But once one has timed out, the other
    /// characters don't wait as long again.
    fn patience(&self, retried: bool) -> Duration {
        let first = self.first_try && !self.health.slow;
        if retried && (first || self.health.timed_out) {
            FIRST_PATIENCE
        } else if self.hurry {
            HURRIED_TIMEOUT
        } else {
            REQUEST_TIMEOUT
        }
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
        Ok(true)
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
