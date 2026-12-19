//! Polarized EVE-Scout feed (spec #131 §1–2): EVE-Scout's public list of
//! the wormholes out of Thera and Turnur, fetched over the clear net.
//!
//! # Use
//!
//! An installation has one [`Feed`], whatever the number of its maps. Call
//! [`Feed::poll`] often (every second suits): it fetches only once every
//! [`POLL_INTERVAL`], the API's `max-age`, with no extra retries. Then:
//!
//! - [`Feed::latest`] is the newest **good copy**: its entries that passed
//!   the checks below, and its generation time. Imports into maps (#235)
//!   work from it.
//! - [`Feed::freshness`] says how fresh the feed is, for the Network menu.
//!   It is worked out on the installation and never stored in a map.
//!
//! # Sharing the load with other members (ADR 0015)
//!
//! Every member that imports a good copy notes when it fetched it in the
//! map, and the import syncs to everyone. Give the feed the oldest such
//! fetch across the maps this installation imports into, by
//! [`Feed::peers_fetched`]: while another member's is newer than this
//! installation's own last fetch, [`Feed::poll`] waits until
//! [`POLL_INTERVAL`] + [`PEER_GRACE`] after it, so one member ends up
//! fetching for a whole map and the rest take over only once it stops. A
//! peer's fetch counts as a good fetch for [`Feed::freshness`] too.
//!
//! # The request
//!
//! One unfiltered `GET https://api.eve-scout.com/v2/public/signatures`, so
//! every hub EVE-Scout publishes is included, with `polarized-esi`'s HTTP
//! setup and user agent. It says nothing about any map. Never over Tor.
//!
//! # A failed poll
//!
//! A network error or timeout, a non-2xx status, a body that isn't the
//! entry list (or has no usable `Expires`), or a valid but **empty** list
//! is a failed poll ([`PollFailure`]). It gives no copy, and
//! [`Feed::latest`] keeps the last good one. An empty list is junk, not
//! "every entry left", so one bad `[]` can't retire every import.
//!
//! # Generation time
//!
//! A copy's `Expires` header − 300 s. CDN copies can be 15+ minutes old and
//! can go backwards in time, so imports order copies by it, not by when
//! they were fetched.
//!
//! # Skipped entries
//!
//! A good copy drops, and logs, each entry that is:
//!
//! - **malformed:** a field the import uses is missing or of the wrong
//!   type; `id` isn't a number; `wh_type` is K162 or unknown to the static
//!   data; either system is unknown to the static data or Abyssal; both
//!   sides are the same system; either sig ID isn't like `ABC-123`;
//! - **expired:** its `expires_at` has passed at the poll.

use std::fmt;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, SystemTime};

use polarized_core::{
    ConnectionId, HoleType, SigId, SignatureKey, Space, SystemId, Timestamp, classify,
};
/// An entry as a good copy lists it, and its ID: defined in core, where
/// the import into a map works from them.
pub use polarized_core::{Entry, EntryId, Listed};
use polarized_sde::Sde;
use reqwest::header::EXPIRES;
use serde::Deserialize;
use url::Url;

#[cfg(feature = "fake")]
pub mod fake;

/// The feed's route, under [`EveScoutConfig::base_url`].
pub const FEED_PATH: &str = "v2/public/signatures";

/// How often the feed is fetched: the API's `max-age`. Polling more often
/// gets nothing new.
pub const POLL_INTERVAL: Duration = Duration::from_secs(300);

/// A copy's generation time is its `Expires` header minus this.
pub const MAX_AGE: Duration = Duration::from_secs(300);

/// After this many failed polls in a row since the last good fetch, the
/// feed counts as [`Freshness::Stale`].
pub const MISSED_POLLS: usize = 2;

/// How much longer than [`POLL_INTERVAL`] after another member's fetch
/// this installation waits before it fetches itself (ADR 0015): time for
/// that member's next fetch to sync here, so the member that fetched last
/// keeps fetching and the others take over only once it stops.
pub const PEER_GRACE: Duration = Duration::from_secs(60);

/// EVE-Scout's website, which the app's credit links open in the system's
/// default browser (#283).
pub const WEBSITE: &str = "https://eve-scout.com/#/";

/// Where EVE-Scout is, and how long a fetch may take.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EveScoutConfig {
    /// The root the route hangs off, ending in `/`.
    pub base_url: Url,
    /// How long a fetch may take before it fails as timed out.
    pub timeout: Duration,
}

impl EveScoutConfig {
    /// The real EVE-Scout.
    pub fn eve_scout() -> Self {
        Self {
            base_url: Url::parse("https://api.eve-scout.com/").expect("a valid built-in URL"),
            timeout: Duration::from_secs(30),
        }
    }
}

/// A good copy of the feed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FeedCopy {
    /// When EVE-Scout generated it: its `Expires` − [`MAX_AGE`].
    pub generated_at: Timestamp,
    /// The entries that passed the checks, in the feed's order.
    pub entries: Vec<Entry>,
    /// What every entry it lists identifies, skipped ones included:
    /// retirement by absence counts an entry the copy lists but skips as
    /// still listed.
    pub listed: Vec<Listed>,
}

/// Why a poll failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PollFailure {
    /// No answer in time.
    TimedOut,
    /// No answer: the connection failed.
    Unreachable,
    /// A non-2xx status.
    Status(u16),
    /// The body isn't the entry list, or `Expires` is missing.
    Junk,
    /// A valid but empty list.
    Empty,
}

impl fmt::Display for PollFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TimedOut => f.write_str("timed out"),
            Self::Unreachable => f.write_str("couldn't be reached"),
            Self::Status(code) => write!(f, "returned HTTP {code}"),
            Self::Junk => f.write_str("returned junk"),
            Self::Empty => f.write_str("returned an empty list"),
        }
    }
}

/// How fresh the feed is on this installation, since launch. A good fetch
/// is this installation's own or, through [`Feed::peers_fetched`], another
/// member's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Freshness {
    /// No poll has finished yet, and no other member has fetched.
    Checking,
    /// The last good fetch was at `fetched_at`, and fewer than
    /// [`MISSED_POLLS`] polls have failed since.
    Fresh { fetched_at: SystemTime },
    /// Every poll since launch failed, and no other member has fetched;
    /// `failure` is the last one's.
    NotReached { failure: PollFailure },
    /// [`MISSED_POLLS`] or more polls in a row failed since the last good
    /// fetch, at `fetched_at`; `failure` is the last one's.
    Stale {
        fetched_at: SystemTime,
        failure: PollFailure,
    },
}

/// What one [`Feed::poll`] did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Polled {
    /// It wasn't due: nothing was fetched.
    NotDue,
    /// A good copy, now [`Feed::latest`].
    Fetched(Arc<FeedCopy>),
    /// A failed poll: no copy.
    Failed(PollFailure),
}

/// The installation's EVE-Scout feed: fetches it on its cadence and keeps
/// the newest good copy and how fresh it is.
pub struct Feed {
    config: EveScoutConfig,
    http: reqwest::Client,
    sde: &'static Sde,
    /// Held through a whole poll, so two at once fetch once.
    polling: tokio::sync::Mutex<()>,
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    /// When the last fetch started.
    last_attempt: Option<SystemTime>,
    last_good: Option<(SystemTime, Arc<FeedCopy>)>,
    /// When the latest polls in a row since the last good fetch (or
    /// launch) failed, at most [`MISSED_POLLS`] of them, and the last
    /// one's failure.
    missed: Vec<SystemTime>,
    last_failure: Option<PollFailure>,
    /// The oldest of other members' latest fetches across the maps this
    /// installation imports into, as last given.
    peers: Option<SystemTime>,
}

impl State {
    /// When another member last fetched, if that was after this
    /// installation's own last fetch started.
    fn newer_peer_fetch(&self) -> Option<SystemTime> {
        self.peers
            .filter(|peers| self.last_attempt.is_none_or(|last| *peers > last))
    }
}

impl Feed {
    /// Checks entries against `sde`.
    pub fn new(config: EveScoutConfig, sde: &'static Sde) -> Self {
        Self {
            http: polarized_esi::http_client(config.timeout),
            config,
            sde,
            polling: tokio::sync::Mutex::new(()),
            state: Mutex::new(State::default()),
        }
    }

    /// Notes when other members last fetched the feed (ADR 0015): the
    /// oldest of their latest fetches across the maps this installation
    /// imports into, or `None` while any of those maps notes none. Each
    /// call replaces the last.
    pub fn peers_fetched(&self, at: Option<SystemTime>) {
        self.lock().peers = at;
    }

    /// Fetches the feed if it is due at `at`: [`POLL_INTERVAL`] since this
    /// installation's last fetch started, if any, and, while another
    /// member has fetched since ([`Feed::peers_fetched`]),
    /// [`POLL_INTERVAL`] + [`PEER_GRACE`] since that member's fetch.
    pub async fn poll(&self, at: SystemTime) -> Polled {
        let _polling = self.polling.lock().await;
        {
            let mut state = self.lock();
            let own_due = state
                .last_attempt
                .is_none_or(|last| at >= last + POLL_INTERVAL);
            let peers_due = state
                .newer_peer_fetch()
                .is_none_or(|peers| at >= peers + POLL_INTERVAL + PEER_GRACE);
            if !(own_due && peers_due) {
                return Polled::NotDue;
            }
            state.last_attempt = Some(at);
        }
        let fetched = self.fetch(at).await;
        let mut state = self.lock();
        match fetched {
            Ok(copy) => {
                let copy = Arc::new(copy);
                state.last_good = Some((at, copy.clone()));
                state.missed.clear();
                state.last_failure = None;
                Polled::Fetched(copy)
            }
            Err(failure) => {
                eprintln!("EVE-Scout's feed {failure}");
                if state.missed.len() == MISSED_POLLS {
                    state.missed.remove(0);
                }
                state.missed.push(at);
                state.last_failure = Some(failure.clone());
                Polled::Failed(failure)
            }
        }
    }

    /// The newest good copy since launch.
    pub fn latest(&self) -> Option<Arc<FeedCopy>> {
        self.lock().last_good.as_ref().map(|(_, copy)| copy.clone())
    }

    /// How fresh the feed is: from the latest good fetch, this
    /// installation's own or another member's.
    pub fn freshness(&self) -> Freshness {
        let state = self.lock();
        let own = state.last_good.as_ref().map(|(at, _)| *at);
        let good = own.max(state.peers);
        match (good, &state.last_failure) {
            (None, None) => Freshness::Checking,
            (None, Some(failure)) => Freshness::NotReached {
                failure: failure.clone(),
            },
            (Some(fetched_at), Some(failure))
                if state.missed.iter().filter(|at| **at > fetched_at).count() >= MISSED_POLLS =>
            {
                Freshness::Stale {
                    fetched_at,
                    failure: failure.clone(),
                }
            }
            (Some(fetched_at), _) => Freshness::Fresh { fetched_at },
        }
    }

    async fn fetch(&self, at: SystemTime) -> Result<FeedCopy, PollFailure> {
        let url = self.config.base_url.join(FEED_PATH).expect("a valid route");
        let response = self.http.get(url).send().await.map_err(failure)?;
        let status = response.status();
        if !status.is_success() {
            return Err(PollFailure::Status(status.as_u16()));
        }
        let expires = response
            .headers()
            .get(EXPIRES)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| httpdate::parse_http_date(v).ok())
            .ok_or(PollFailure::Junk)?;
        let body = response.bytes().await.map_err(failure)?;
        let raw: Vec<serde_json::Value> =
            serde_json::from_slice(&body).map_err(|_| PollFailure::Junk)?;
        if raw.is_empty() {
            return Err(PollFailure::Empty);
        }
        let generated_at = expires.checked_sub(MAX_AGE).unwrap_or(expires);
        let listed = raw.iter().map(listed).collect();
        let entries = raw
            .into_iter()
            .filter_map(|value| match check(value, self.sde, timestamp(at)) {
                Ok(entry) => Some(entry),
                Err(skipped) => {
                    eprintln!("skipping an EVE-Scout entry: {skipped}");
                    None
                }
            })
            .collect();
        Ok(FeedCopy {
            generated_at: timestamp(generated_at),
            entries,
            listed,
        })
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }
}

fn failure(e: reqwest::Error) -> PollFailure {
    if e.is_timeout() {
        PollFailure::TimedOut
    } else if e.is_decode() || e.is_body() {
        PollFailure::Junk
    } else {
        PollFailure::Unreachable
    }
}

/// An entry as the feed sends it: only the fields the import uses.
#[derive(Deserialize)]
struct RawEntry {
    id: RawId,
    out_system_id: u32,
    out_signature: String,
    in_system_id: u32,
    in_signature: String,
    wh_type: String,
    wh_exits_outward: bool,
    created_at: String,
    updated_at: Option<String>,
    expires_at: String,
}

/// A string in the live feed, a number in EVE-Scout's own spec.
#[derive(Deserialize)]
#[serde(untagged)]
enum RawId {
    Text(String),
    Number(u64),
}

/// Why an entry was skipped.
struct Skipped {
    id: Option<String>,
    why: String,
}

impl fmt::Display for Skipped {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.id {
            Some(id) => write!(f, "entry {id}: {}", self.why),
            None => f.write_str(&self.why),
        }
    }
}

/// What `value` identifies, as far as its `id`, systems and hub signature
/// parse, without the checks: a skipped entry is still listed.
fn listed(value: &serde_json::Value) -> Listed {
    let id = match &value["id"] {
        serde_json::Value::String(text) => text.trim().parse().ok(),
        serde_json::Value::Number(n) => n.as_u64(),
        _ => None,
    }
    .map(EntryId);
    let system = |field: &str| {
        value[field]
            .as_u64()
            .and_then(|id| u32::try_from(id).ok())
            .map(SystemId)
    };
    let connection = (|| {
        let hub = system("out_system_id")?;
        let far = system("in_system_id")?;
        let sig_id = SigId::parse(value["out_signature"].as_str()?).ok()?;
        let key = SignatureKey {
            system_id: hub,
            sig_id,
        };
        ConnectionId::founded(hub, far, key).ok()
    })();
    Listed { id, connection }
}

/// `value` as an entry, unless it is malformed or expired at `now`.
fn check(value: serde_json::Value, sde: &Sde, now: Timestamp) -> Result<Entry, Skipped> {
    let raw: RawEntry = serde_json::from_value(value).map_err(|e| Skipped {
        id: None,
        why: format!("malformed: {e}"),
    })?;
    let id_text = match &raw.id {
        RawId::Text(text) => text.clone(),
        RawId::Number(n) => n.to_string(),
    };
    let skip = |why: String| Skipped {
        id: Some(id_text.clone()),
        why,
    };
    let id = match &raw.id {
        RawId::Text(text) => text.trim().parse().ok(),
        RawId::Number(n) => Some(*n),
    }
    .map(EntryId)
    .ok_or_else(|| skip("its id isn't a number".into()))?;
    let (wh_type, lifetime) = HoleType::parse(&raw.wh_type)
        .ok()
        .and_then(|t| {
            let lifetime = sde.hole_type(&t)?.info.as_ref()?.lifetime;
            Some((t, lifetime))
        })
        .ok_or_else(|| skip(format!("hole type {:?} is K162 or unknown", raw.wh_type)))?;
    let hub = known_system(raw.out_system_id, sde).ok_or_else(|| {
        skip(format!(
            "system {} is unknown or Abyssal",
            raw.out_system_id
        ))
    })?;
    let far = known_system(raw.in_system_id, sde)
        .ok_or_else(|| skip(format!("system {} is unknown or Abyssal", raw.in_system_id)))?;
    if hub == far {
        return Err(skip("both sides are the same system".into()));
    }
    let hub_sig = SigId::parse(&raw.out_signature)
        .map_err(|_| skip(format!("{:?} isn't a sig ID", raw.out_signature)))?;
    let far_sig = SigId::parse(&raw.in_signature)
        .map_err(|_| skip(format!("{:?} isn't a sig ID", raw.in_signature)))?;
    let time = |text: &str| {
        humantime::parse_rfc3339(text)
            .map(timestamp)
            .map_err(|_| skip(format!("{text:?} isn't a time")))
    };
    let created_at = time(&raw.created_at)?;
    let updated_at = match &raw.updated_at {
        Some(text) => time(text)?,
        None => created_at,
    };
    let expires_at = time(&raw.expires_at)?;
    if expires_at <= now {
        return Err(skip("expired".into()));
    }
    Ok(Entry {
        id,
        hub,
        hub_sig,
        far,
        far_sig,
        wh_type,
        exits_outward: raw.wh_exits_outward,
        created_at,
        updated_at,
        expires_at,
        lifetime,
    })
}

/// `id` if the static data knows it and it isn't Abyssal.
fn known_system(id: u32, sde: &Sde) -> Option<SystemId> {
    let id = SystemId(id);
    (sde.system(id).is_some() && classify(id) != Space::Abyssal).then_some(id)
}

fn timestamp(at: SystemTime) -> Timestamp {
    let millis = match at.duration_since(SystemTime::UNIX_EPOCH) {
        Ok(d) => d.as_millis() as i64,
        Err(e) => -(e.duration().as_millis() as i64),
    };
    Timestamp(millis)
}
