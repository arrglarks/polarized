//! Polarized zKillboard feed (spec #382 §2): the kills zKillboard
//! publishes, read in order over the clear net.
//!
//! # Use
//!
//! An installation has one [`Feed`], whatever the number of its maps, and
//! hands it to the runtime's `KillReader`, which decides when it reads
//! ([`KillFeed`]). It
//! reads nothing until [`Feed::start`], which says where from ([`Start`]),
//! and stops at [`Feed::stop`]. While it reads, call
//! [`Feed::poll`] with the time now whenever [`Feed::due`] says, or more
//! often: each call makes at most one request, and none before one is due.
//! Then:
//!
//! - [`Polled::Read`] is the next kill, with its number. The feed keeps no
//!   kills.
//! - [`Feed::state`] says how the reading is going, for the Network menu.
//! - [`Polled::Missing`] is for a start from a number another member sent
//!   ([`Start::After`]): it has no file (ADR 0020).
//!
//! # The requests
//!
//! R2Z2, zKillboard's live feed, is one static file per kill, numbered in
//! order, the same for every client and kept for at least 24 hours. Reading
//! it is one `GET https://r2z2.zkillboard.com/ephemeral/<number>.json` per
//! kill, with `polarized-esi`'s HTTP setup and user agent. There is no
//! filter, so the requests say nothing about any map. Never over Tor.
//!
//! The pointer (`ephemeral/sequence.json`) gives the newest number. It is
//! read only to find the first file of the last 3 hours: for
//! [`Start::Recent`], and when reading has fallen further back than that,
//! as after the computer slept, since the next number's file may be gone.
//!
//! # zKillboard's limits
//!
//! They count per address, so they outlast a stop:
//!
//! - requests start at least [`PACE`] apart, one at a time;
//! - after a 404, nothing is asked for [`NO_FILE_WAIT`] and a random part
//!   of [`NO_FILE_SPREAD`], and then the same
//!   number again;
//! - after a failure ([`Failure`]) the same request is made again,
//!   [`MIN_BACKOFF`] later and up to [`MAX_BACKOFF`] after more in a row;
//! - after a 429 or 403, nothing is asked for as long as `Retry-After`
//!   says, or [`UNTOLD_BLOCK`] if it says nothing usable.
//!
//! These waits count from the answer, so the time a request took is added
//! to the time passed to [`Feed::poll`].
//!
//! # Whose clock
//!
//! How old a file is goes by zKillboard's own clock, the `Date` of its
//! answer: a wrong clock here must not decide which kills the other members
//! get. When to ask next goes by the time passed in.
//!
//! # What is kept of a file
//!
//! Only what [`ReadKill`] holds. The pilots, corporations and alliances in
//! a file are never parsed, so they can't be kept or logged. A kill without
//! an ISK value has none, and one without an NPC mark counts as not done
//! only by NPCs. A file whose kill lacks anything else is skipped, and the
//! log names the number and the field. A body that isn't the file asked for
//! is a failure, as a login page answering for zKillboard would be.

use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant, SystemTime};

use polarized_core::{KillmailId, RECENT_KILL, SystemId, Timestamp};
use polarized_runtime::BoxFuture;
use polarized_runtime::kill_feed::KillFeed;
pub use polarized_runtime::kill_feed::{Failure, FeedState, Polled, ReadKill, Start};
use reqwest::StatusCode;
use reqwest::header::{DATE, HeaderMap, RETRY_AFTER};
use url::Url;

#[cfg(feature = "fake")]
pub mod fake;
mod file;
mod search;

use file::FeedFile;
use search::Search;

/// The route that gives the newest file's number, under
/// [`ZkillboardConfig::base_url`].
pub const POINTER_PATH: &str = "ephemeral/sequence.json";

/// The route of `number`'s file, under [`ZkillboardConfig::base_url`].
pub fn file_path(number: u64) -> String {
    format!("ephemeral/{number}.json")
}

/// zKillboard's website, which the app's link opens in the system's default
/// browser.
pub const WEBSITE: &str = "https://zkillboard.com/";

/// zKillboard's page of the kill `id`. Only for the user's browser: asking
/// for it names the kill, which reading the feed never does.
pub fn kill_page(id: KillmailId) -> Url {
    page(format!("kill/{}/", id.0))
}

/// zKillboard's page of `system`, with the kills there. As for
/// [`kill_page`], only for the user's browser.
pub fn system_page(system: SystemId) -> Url {
    page(format!("system/{}/", system.0))
}

fn page(path: String) -> Url {
    Url::parse(&format!("{WEBSITE}{path}")).expect("a number is valid in a URL")
}

/// The shortest time between two requests: at most 5 files a second, a
/// third of zKillboard's own limit, because members behind one address
/// share that limit.
pub const PACE: Duration = Duration::from_millis(200);

/// How long to wait after a 404 before asking for anything again:
/// zKillboard's own rule.
pub const NO_FILE_WAIT: Duration = Duration::from_secs(6);

/// The most that is added to [`NO_FILE_WAIT`], at random each time. Two
/// members that ask at the same moments never hear from each other of a file
/// they haven't read themselves, so both would go on reading (ADR 0020).
pub const NO_FILE_SPREAD: Duration = Duration::from_secs(2);

/// How long to wait after a first failure. It doubles with each one in a
/// row, up to [`MAX_BACKOFF`].
pub const MIN_BACKOFF: Duration = Duration::from_secs(6);

/// The longest wait after a failure that isn't a block.
pub const MAX_BACKOFF: Duration = Duration::from_secs(60);

/// How long to wait when blocked without being told how long: what
/// zKillboard's wiki gives as the length of a ban.
pub const UNTOLD_BLOCK: Duration = Duration::from_secs(3600);

/// The longest wait zKillboard can ask for: only there so that a
/// nonsensical one is still a time.
const LONGEST_BLOCK: Duration = Duration::from_secs(365 * 24 * 3600);

/// A clock behind the last request by more than this has been set back,
/// rather than read before a request that took a while.
const CLOCK_SLACK: Duration = Duration::from_secs(60);

/// How far behind the feed still counts as [`FeedState::Reading`].
pub const CAUGHT_UP: Duration = Duration::from_secs(120);

/// How far back [`Start::Recent`] goes: as long as a kill is recent.
pub const RECENT: Duration = RECENT_KILL;

/// Reading that is more than this further behind than [`RECENT`], or has
/// had no answer for that long, skips to the last 3 hours. The slack keeps
/// a slow start at the 3-hour mark from starting over.
const SKIP_SLACK: Duration = Duration::from_secs(600);

/// Where zKillboard's feed is, and how long a request may take.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ZkillboardConfig {
    /// The root the routes hang off, ending in `/`.
    pub base_url: Url,
    /// How long a request may take before it fails as timed out.
    pub timeout: Duration,
    /// What is added to every [`NO_FILE_WAIT`], instead of a random part of
    /// [`NO_FILE_SPREAD`]. For tests.
    pub no_file_spread: Option<Duration>,
}

impl ZkillboardConfig {
    /// The real zKillboard.
    pub fn zkillboard() -> Self {
        Self {
            base_url: Url::parse("https://r2z2.zkillboard.com/").expect("a valid built-in URL"),
            timeout: Duration::from_secs(30),
            no_file_spread: None,
        }
    }
}

/// The installation's reader of zKillboard's feed: where it is, and what
/// zKillboard's limits allow next.
pub struct Feed {
    config: ZkillboardConfig,
    http: reqwest::Client,
    /// Held through a whole request, so there is only ever one.
    asking: tokio::sync::Mutex<()>,
    state: Mutex<State>,
}

/// Where the reading is.
#[derive(Clone)]
enum Position {
    /// This number's file is next.
    At(u64),
    /// This number's file is next, only to see whether there is one: reading
    /// starts after it.
    Checking(u64),
    /// The pointer is next, to find the first recent file above `floor`.
    Pointer { floor: u64 },
    /// The newest file is next, for the same.
    Newest { number: u64, floor: u64 },
    /// The search between that one and `floor` goes on, with `number`.
    Searching { search: Search, number: u64 },
}

impl Position {
    /// Reading goes on after `number`'s file. There is none after the
    /// highest number there can be: a member may have made that one up.
    fn after_file(number: u64) -> Self {
        Self::At(number.saturating_add(1))
    }

    /// Where `search` goes on, or reading starts if it is over.
    fn after(search: Search) -> Self {
        match search.next() {
            Ok(number) => Self::Searching { search, number },
            Err(first) => Self::At(first),
        }
    }
}

#[derive(Default)]
struct State {
    /// `None` while not reading.
    position: Option<Position>,
    /// When zKillboard last answered, or the first poll since the start.
    answered: Option<SystemTime>,
    /// Counts the starts and stops, to tell whether one came during a
    /// request.
    moves: u64,
    /// How far behind the last file was, or zero after a 404, since the
    /// start.
    behind: Option<Duration>,
    // What follows belongs to zKillboard's limits, so it outlasts a stop.
    /// Nothing is asked before this ends.
    wait: Option<Wait>,
    /// The failures in a row, and the last one.
    failures: u32,
    failure: Option<Failure>,
    /// Whether the wait is one zKillboard asked for.
    asked: bool,
}

/// A wait of `length` from `since`.
#[derive(Clone, Copy)]
struct Wait {
    since: SystemTime,
    length: Duration,
}

impl Wait {
    fn end(&self) -> SystemTime {
        self.since + self.length
    }
}

impl State {
    /// Whether something may be asked at `at`.
    fn ready(&mut self, at: SystemTime) -> bool {
        let Some(wait) = &mut self.wait else {
            return true;
        };
        if at + CLOCK_SLACK < wait.since {
            // The clock was set back: wait from now instead.
            wait.since = at;
        }
        at >= wait.end()
    }

    fn due(&self) -> SystemTime {
        self.wait.map_or(SystemTime::UNIX_EPOCH, |wait| wait.end())
    }

    fn move_to(&mut self, position: Option<Position>) {
        self.position = position;
        self.answered = None;
        self.moves += 1;
        self.behind = None;
    }

    /// Reads `number`'s file, if it is there, when it is `now` for
    /// zKillboard.
    fn read(&mut self, number: u64, file: Option<FeedFile>, now: SystemTime) -> Polled {
        let Some(file) = file else {
            self.behind = Some(Duration::ZERO);
            return Polled::NoFile;
        };
        if let Some(uploaded_at) = file.uploaded_at {
            self.behind = Some(since(uploaded_at, now));
        }
        self.position = Some(match self.behind {
            Some(behind) if behind > RECENT + SKIP_SLACK => Position::Pointer { floor: number },
            _ => Position::after_file(number),
        });
        match (file.kill, file.uploaded_at.ok_or("uploaded_at")) {
            (Ok(kill), Ok(uploaded_at)) => Polled::Read(ReadKill {
                number,
                kill,
                uploaded_at,
            }),
            (Err(field), _) | (_, Err(field)) => {
                eprintln!("skipping zKillboard's file {number}: no usable {field}");
                Polled::Skipped { number }
            }
        }
    }
}

/// What zKillboard answered, and when.
struct Answer {
    /// When it came, by the caller's clock.
    at: SystemTime,
    /// zKillboard's own clock then, if it said, else the caller's.
    zkillboard_time: SystemTime,
    /// The body, or `None` if there is no such file.
    body: Result<Option<Vec<u8>>, Refusal>,
}

/// Why there is no body.
struct Refusal {
    failure: Failure,
    /// How long zKillboard asked to wait.
    asked: Option<Duration>,
}

impl From<Failure> for Refusal {
    fn from(failure: Failure) -> Self {
        Self {
            failure,
            asked: None,
        }
    }
}

impl Feed {
    /// It reads nothing until [`start`](Self::start).
    pub fn new(config: ZkillboardConfig) -> Self {
        Self {
            http: polarized_esi::http_client(config.timeout),
            config,
            asking: tokio::sync::Mutex::new(()),
            state: Mutex::new(State::default()),
        }
    }

    /// Reads from `from` on, wherever it was reading before. A wait
    /// zKillboard is owed goes on.
    pub fn start(&self, from: Start) {
        self.lock().move_to(Some(match from {
            Start::At(number) => Position::At(number),
            Start::After(number) => Position::Checking(number),
            Start::Recent => Position::Pointer { floor: 0 },
        }));
    }

    /// Stops reading.
    pub fn stop(&self) {
        self.lock().move_to(None);
    }

    /// When the next request may be made, or `None` when not reading.
    /// Polling earlier does nothing.
    pub fn due(&self) -> Option<SystemTime> {
        let state = self.lock();
        state.position.as_ref().map(|_| state.due())
    }

    /// How the reading is going.
    pub fn state(&self) -> FeedState {
        let state = self.lock();
        if state.position.is_none() {
            return FeedState::Stopped;
        }
        // Not while it looks for where to read.
        let reading = matches!(state.position, Some(Position::At(_)));
        match (&state.failure, state.behind.filter(|_| reading)) {
            (Some(Failure::Blocked(_)), _) => FeedState::Blocked {
                until: state.due(),
                asked: state.asked,
            },
            (Some(failure), _) => FeedState::Failing {
                failure: failure.clone(),
                retry_at: state.due(),
            },
            (None, None) => FeedState::Starting,
            (None, Some(to_go)) if to_go > CAUGHT_UP => FeedState::CatchingUp { to_go },
            (None, Some(_)) => FeedState::Reading,
        }
    }

    /// Makes the next request if one is due at `at`, the time now.
    pub async fn poll(&self, at: SystemTime) -> Polled {
        let _asking = self.asking.lock().await;
        let (position, moves) = {
            let mut state = self.lock();
            if !state.ready(at) {
                return Polled::NotDue;
            }
            let answered = *state.answered.get_or_insert(at);
            match state.position.clone() {
                None => return Polled::NotDue,
                // Asleep or cut off for hours: its file may be gone.
                Some(Position::At(number)) if at > answered + RECENT + SKIP_SLACK => {
                    let floor = number.saturating_sub(1);
                    (Position::Pointer { floor }, state.moves)
                }
                Some(position) => (position, state.moves),
            }
        };
        match position {
            Position::Pointer { floor } => {
                let mut answer = self.ask(POINTER_PATH, at).await;
                if let Ok(None) = answer.body {
                    // Unlike a file, it is always there.
                    answer.body = Err(Failure::Status(404).into());
                }
                let newest = self.settle(answer, file::parse_pointer);
                self.go_on(at, moves, newest, |state, newest| {
                    state.position = Some(match newest {
                        Some(number) if number > floor => Position::Newest { number, floor },
                        _ => Position::after_file(floor),
                    });
                    Polled::Searching
                })
            }
            Position::Newest { number, floor } => {
                let (file, now) = self.fetch(number, at).await;
                self.go_on(at, moves, file, |state, file| {
                    // With no file yet, it is asked for again.
                    if let Some(file) = file {
                        let mark = file::timestamp(now - RECENT);
                        state.position = Some(match file.uploaded_at {
                            Some(uploaded_at) if uploaded_at < mark => Position::after_file(number),
                            uploaded_at => {
                                Position::after(Search::new(mark, (number, uploaded_at), floor))
                            }
                        });
                    }
                    Polled::Searching
                })
            }
            Position::Searching { mut search, number } => {
                let (file, _) = self.fetch(number, at).await;
                self.go_on(at, moves, file, |state, file| {
                    match file {
                        Some(file) => search.uploaded(number, file.uploaded_at),
                        None => search.missing(number),
                    }
                    state.position = Some(Position::after(search));
                    Polled::Searching
                })
            }
            Position::Checking(number) => {
                let (file, now) = self.fetch(number, at).await;
                self.go_on(at, moves, file, |state, file| {
                    let Some(file) = file else {
                        state.move_to(None);
                        return Polled::Missing { number };
                    };
                    let recent = (file.uploaded_at).is_none_or(|at| since(at, now) <= RECENT);
                    state.position = Some(match recent {
                        true => Position::after_file(number),
                        false => Position::Pointer { floor: number },
                    });
                    Polled::Searching
                })
            }
            Position::At(number) => {
                let (file, now) = self.fetch(number, at).await;
                self.go_on(at, moves, file, |state, file| state.read(number, file, now))
            }
        }
    }

    /// Fetches `number`'s file, `None` if there is none, and says what time
    /// it is for zKillboard.
    async fn fetch(
        &self,
        number: u64,
        at: SystemTime,
    ) -> (Result<Option<FeedFile>, Failure>, SystemTime) {
        let answer = self.ask(&file_path(number), at).await;
        let now = answer.zkillboard_time;
        (self.settle(answer, |body| file::parse(body, number)), now)
    }

    /// Goes on with what was asked at `at`, unless it failed or reading was
    /// started or stopped since `moves`.
    fn go_on<T>(
        &self,
        at: SystemTime,
        moves: u64,
        answer: Result<T, Failure>,
        then: impl FnOnce(&mut State, T) -> Polled,
    ) -> Polled {
        let mut state = self.lock();
        if state.moves != moves {
            return Polled::NotDue;
        }
        match answer {
            Ok(answer) => {
                state.answered = Some(at);
                then(&mut state, answer)
            }
            Err(failure) => Polled::Failed(failure),
        }
    }

    /// Asks for `path` at `at`.
    async fn ask(&self, path: &str, at: SystemTime) -> Answer {
        self.lock().wait = Some(Wait {
            since: at,
            length: PACE,
        });
        let started = Instant::now();
        let url = self.config.base_url.join(path).expect("a valid route");
        let sent = self.http.get(url).send().await;
        let zkillboard_time = sent.as_ref().ok().and_then(|r| date(r.headers()));
        let body = match sent {
            Err(e) => Err(failure(e).into()),
            Ok(response) => {
                let status = response.status();
                match status {
                    StatusCode::NOT_FOUND => Ok(None),
                    StatusCode::TOO_MANY_REQUESTS | StatusCode::FORBIDDEN => Err(Refusal {
                        failure: Failure::Blocked(status.as_u16()),
                        asked: retry_after(response.headers(), zkillboard_time.unwrap_or(at)),
                    }),
                    _ if !status.is_success() => Err(Failure::Status(status.as_u16()).into()),
                    _ => match response.bytes().await {
                        Ok(body) => Ok(Some(body.to_vec())),
                        Err(e) => Err(failure(e).into()),
                    },
                }
            }
        };
        Answer {
            at: at + started.elapsed(),
            zkillboard_time: zkillboard_time.unwrap_or(at),
            body,
        }
    }

    /// Reads `answer`'s body with `parse`, which gives `None` for junk, and
    /// notes how long to wait after it. `Ok(None)` means there is no file.
    fn settle<T>(
        &self,
        answer: Answer,
        parse: impl FnOnce(&[u8]) -> Option<T>,
    ) -> Result<Option<T>, Failure> {
        let parsed = match answer.body {
            Ok(Some(body)) => match parse(&body) {
                Some(parsed) => Ok(Some(parsed)),
                None => Err(Failure::Junk.into()),
            },
            Ok(None) => Ok(None),
            Err(refusal) => Err(refusal),
        };
        let mut state = self.lock();
        match parsed {
            Ok(parsed) => {
                if parsed.is_none() {
                    state.wait = Some(Wait {
                        since: answer.at,
                        length: NO_FILE_WAIT
                            + self.config.no_file_spread.unwrap_or_else(random_spread),
                    });
                }
                state.failures = 0;
                state.failure = None;
                Ok(parsed)
            }
            Err(Refusal { failure, asked }) => {
                let backoff = MIN_BACKOFF
                    .saturating_mul(2u32.saturating_pow(state.failures))
                    .min(MAX_BACKOFF);
                state.wait = Some(Wait {
                    since: answer.at,
                    length: match failure {
                        Failure::Blocked(_) => asked.map_or(UNTOLD_BLOCK, |asked| {
                            asked.clamp(MIN_BACKOFF, LONGEST_BLOCK)
                        }),
                        _ => backoff,
                    },
                });
                state.asked = asked.is_some();
                state.failures = state.failures.saturating_add(1);
                // A row of the same failure is logged once.
                if state.failure.as_ref() != Some(&failure) {
                    eprintln!("zKillboard's feed {failure}");
                }
                state.failure = Some(failure.clone());
                Err(failure)
            }
        }
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// The feed as the runtime reads it ([`polarized_runtime::KillReader`]).
impl KillFeed for Feed {
    fn start(&self, from: Start) {
        self.start(from)
    }

    fn stop(&self) {
        self.stop()
    }

    fn poll(&self, at: SystemTime) -> BoxFuture<'_, Polled> {
        Box::pin(self.poll(at))
    }

    fn due(&self) -> Option<SystemTime> {
        self.due()
    }

    fn state(&self) -> FeedState {
        self.state()
    }
}

fn failure(e: reqwest::Error) -> Failure {
    if e.is_timeout() {
        Failure::TimedOut
    } else if e.is_decode() || e.is_body() {
        Failure::Junk
    } else {
        Failure::Unreachable
    }
}

/// zKillboard's own clock. The answers come through a cache, but `Date` is
/// the time of the answer, not of the copy.
fn date(headers: &HeaderMap) -> Option<SystemTime> {
    httpdate::parse_http_date(headers.get(DATE)?.to_str().ok()?).ok()
}

/// `Retry-After`: whole seconds, or a date to compare with `now`.
fn retry_after(headers: &HeaderMap, now: SystemTime) -> Option<Duration> {
    let value = headers.get(RETRY_AFTER)?.to_str().ok()?.trim();
    match value.parse() {
        Ok(seconds) => Some(Duration::from_secs(seconds)),
        Err(_) => {
            let until = httpdate::parse_http_date(value).ok()?;
            Some(until.duration_since(now).unwrap_or_default())
        }
    }
}

/// A random part of [`NO_FILE_SPREAD`].
fn random_spread() -> Duration {
    let random = getrandom::u64().expect("the OS random number source failed");
    Duration::from_millis(random % (NO_FILE_SPREAD.as_millis() as u64 + 1))
}

/// How long before `now` something was uploaded.
fn since(uploaded_at: Timestamp, now: SystemTime) -> Duration {
    let millis = file::timestamp(now).0.saturating_sub(uploaded_at.0);
    Duration::from_millis(millis.max(0) as u64)
}
