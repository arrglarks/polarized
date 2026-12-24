//! A fake zKillboard server (feature `fake`), like the fake EVE-Scout: it
//! serves the feed's files and pointer as a test published them, or a
//! failure, a block, junk or nothing at all. No test calls the live feed.
//!
//! Like the real feed, it has a file under **every** number up to the first
//! one published: old kills, uploaded [`OLD_FILES`] before it. So a client
//! looking for the 3-hour mark finds files wherever it looks. A number past
//! the newest file, or in a gap a test left, answers 404.

use std::collections::BTreeMap;
use std::net::Ipv4Addr;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, SystemTime};

use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::task::JoinHandle;
use url::Url;

use crate::{POINTER_PATH, ZkillboardConfig, file_path};

/// How long [`FakeZkillboard::config`]'s requests wait before timing out.
pub const FAKE_TIMEOUT: Duration = Duration::from_millis(500);

/// The newest number before a test publishes anything.
pub const FIRST_NUMBER: u64 = 1000;

/// How long before the first published file the ones below it were uploaded.
pub const OLD_FILES: Duration = Duration::from_secs(12 * 3600);

/// A character ID in every file the fake serves, which no client may keep.
pub const PILOT: u64 = 2_112_000_001;
/// A corporation ID in every file, likewise.
pub const CORPORATION: u64 = 98_000_001;
/// An alliance ID in every file, likewise.
pub const ALLIANCE: u64 = 99_000_001;

/// One kill as the fake publishes it. [`FakeKill::new`] fills in a valid
/// one; tests change fields to make it otherwise.
#[derive(Debug, Clone, PartialEq)]
pub struct FakeKill {
    pub killmail_id: u64,
    pub system: u32,
    pub killed_at: SystemTime,
    pub ship_type: u32,
    /// `None` leaves the field out.
    pub npc: Option<bool>,
    /// `None` leaves the field out.
    pub total_value: Option<f64>,
    pub uploaded_at: SystemTime,
}

impl FakeKill {
    /// A Rifter killed by players in `system`, 3 minutes before it was
    /// uploaded.
    pub fn new(killmail_id: u64, system: u32, uploaded_at: SystemTime) -> Self {
        Self {
            killmail_id,
            system,
            killed_at: uploaded_at - Duration::from_secs(180),
            ship_type: 587,
            npc: Some(false),
            total_value: Some(406_987.95),
            uploaded_at,
        }
    }

    /// The file as the live feed serves it under `number`, with the fields
    /// the client ignores too.
    pub fn to_json(&self, number: u64) -> Value {
        let mut zkb = json!({
            "locationID": 40339004,
            "hash": "0123456789abcdef0123456789abcdef01234567",
            "fittedValue": 382998.2,
            "droppedValue": 23989.75,
            "destroyedValue": 382998.2,
            "totalDroppableValue": 36909.11,
            "points": 1,
            "solo": false,
            "awox": false,
            "labels": ["tz:au", "cat:6", "#:1", "pvp", "loc:w-space", "isk:under1b"],
            "attackerCount": 1,
            "href": "https://example.com/killmail",
        });
        if let Some(npc) = self.npc {
            zkb["npc"] = npc.into();
        }
        if let Some(value) = self.total_value {
            zkb["totalValue"] = value.into();
        }
        json!({
            "killmail_id": self.killmail_id,
            "hash": "0123456789abcdef0123456789abcdef01234567",
            "esi": {
                "killmail_id": self.killmail_id,
                "attackers": [{
                    "alliance_id": ALLIANCE,
                    "character_id": PILOT,
                    "corporation_id": CORPORATION,
                    "damage_done": 1200,
                    "final_blow": true,
                    "security_status": -1.5,
                    "ship_type_id": 29990,
                    "weapon_type_id": 2456,
                }],
                "killmail_time": humantime::format_rfc3339_seconds(self.killed_at).to_string(),
                "solar_system_id": self.system,
                "victim": {
                    "alliance_id": ALLIANCE,
                    "character_id": PILOT,
                    "corporation_id": CORPORATION,
                    "damage_taken": 1200,
                    "items": [],
                    "position": { "x": 1.0, "y": 2.0, "z": 3.0 },
                    "ship_type_id": self.ship_type,
                },
            },
            "zkb": zkb,
            "uploaded_at": unix_seconds(self.uploaded_at),
            "sequence_id": number,
        })
    }
}

/// How the fake answers instead of serving the feed.
#[derive(Debug, Clone)]
pub enum FakeAnswer {
    /// A 200 with this body.
    Body(String),
    /// This status with an empty JSON body.
    Status(u16),
    /// This status with this `Retry-After`: 429 or 403 for a block.
    Blocked { status: u16, retry_after: String },
    /// Accepts the request and never answers, so the client times out.
    Hang,
}

/// One request the fake received.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FakeRequest {
    pub method: String,
    /// The path and query, as sent.
    pub target: String,
    pub user_agent: Option<String>,
}

impl FakeRequest {
    /// The number whose file was asked for; `None` for the pointer.
    pub fn number(&self) -> Option<u64> {
        number_of(&self.target)
    }
}

#[derive(Default)]
struct State {
    kills: BTreeMap<u64, FakeKill>,
    /// The number the pointer gives, if not the newest.
    pointer: Option<u64>,
    /// Files below this number are gone.
    expired_below: u64,
    /// Instead of everything.
    answer: Option<FakeAnswer>,
    /// Instead of one path.
    answers: BTreeMap<String, FakeAnswer>,
    clock: Option<SystemTime>,
    requests: Vec<FakeRequest>,
}

impl State {
    fn newest(&self) -> u64 {
        self.kills.keys().last().copied().unwrap_or(FIRST_NUMBER)
    }

    /// The file under `number`, if there is one.
    fn file(&self, number: u64) -> Option<Value> {
        if let Some(kill) = self.kills.get(&number) {
            return Some(kill.to_json(number));
        }
        let first = self.kills.first_key_value();
        let below = first.map_or(FIRST_NUMBER + 1, |(first, _)| *first);
        if number < self.expired_below || number >= below {
            return None;
        }
        let uploaded_at = first.map_or_else(SystemTime::now, |(_, kill)| kill.uploaded_at);
        // Jita.
        Some(FakeKill::new(number, 30_000_142, uploaded_at - OLD_FILES).to_json(number))
    }
}

/// A fake zKillboard on 127.0.0.1, until dropped.
pub struct FakeZkillboard {
    url: Url,
    state: Arc<Mutex<State>>,
    server: JoinHandle<()>,
}

impl FakeZkillboard {
    /// Starts it, with only old files so far, up to [`FIRST_NUMBER`].
    pub async fn start() -> Self {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
            .await
            .expect("the fake zKillboard binds");
        let port = listener.local_addr().expect("a bound address").port();
        let state = Arc::new(Mutex::new(State::default()));
        let server = tokio::spawn({
            let state = state.clone();
            async move {
                while let Ok((stream, _)) = listener.accept().await {
                    tokio::spawn(serve(stream, state.clone()));
                }
            }
        });
        Self {
            url: Url::parse(&format!("http://127.0.0.1:{port}/")).expect("a valid URL"),
            state,
            server,
        }
    }

    /// Where it is.
    pub fn url(&self) -> Url {
        self.url.clone()
    }

    /// A config for it, timing out after [`FAKE_TIMEOUT`], with nothing
    /// added to the wait after a 404.
    pub fn config(&self) -> ZkillboardConfig {
        ZkillboardConfig {
            base_url: self.url(),
            timeout: FAKE_TIMEOUT,
            no_file_spread: Some(Duration::ZERO),
        }
    }

    /// Publishes `kill` under the next number, and returns that number.
    pub fn publish(&self, kill: FakeKill) -> u64 {
        let mut state = self.lock();
        let number = state.newest() + 1;
        state.kills.insert(number, kill);
        number
    }

    /// Publishes `kill` under `number`. Publish in the order of upload: a
    /// client relies on upload times rising with the numbers.
    pub fn publish_as(&self, number: u64, kill: FakeKill) {
        self.lock().kills.insert(number, kill);
    }

    /// Makes the pointer give `number` rather than the newest file's.
    pub fn point_at(&self, number: u64) {
        self.lock().pointer = Some(number);
    }

    /// Deletes the old files below `number`, so they answer 404.
    pub fn expire_below(&self, number: u64) {
        self.lock().expired_below = number;
    }

    /// Answers every request from now on with `answer`.
    pub fn answer(&self, answer: FakeAnswer) {
        self.lock().answer = Some(answer);
    }

    /// Answers requests for `number`'s file from now on with `answer`.
    pub fn answer_number(&self, number: u64, answer: FakeAnswer) {
        self.lock().answers.insert(file_path(number), answer);
    }

    /// Answers requests for the pointer from now on with `answer`.
    pub fn answer_pointer(&self, answer: FakeAnswer) {
        self.lock().answers.insert(POINTER_PATH.into(), answer);
    }

    /// Serves the feed again, after any of the answers above.
    pub fn recover(&self) {
        let mut state = self.lock();
        state.answer = None;
        state.answers.clear();
    }

    /// Sends `at` as the `Date` of every answer from now on. Until this is
    /// called no `Date` is sent, and the client goes by the time it is
    /// passed.
    pub fn set_clock(&self, at: SystemTime) {
        self.lock().clock = Some(at);
    }

    /// Every request so far.
    pub fn requests(&self) -> Vec<FakeRequest> {
        self.lock().requests.clone()
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }
}

impl Drop for FakeZkillboard {
    fn drop(&mut self) {
        self.server.abort();
    }
}

async fn serve(mut stream: TcpStream, state: Arc<Mutex<State>>) {
    let mut buf = Vec::new();
    let head = loop {
        if let Some(end) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break String::from_utf8_lossy(&buf[..end]).into_owned();
        }
        let mut chunk = [0u8; 4096];
        match stream.read(&mut chunk).await {
            Ok(0) | Err(_) => return,
            Ok(n) => buf.extend_from_slice(&chunk[..n]),
        }
    };
    let mut lines = head.split("\r\n");
    let mut request_line = lines.next().unwrap_or("").split(' ');
    let method = request_line.next().unwrap_or("").to_string();
    let target = request_line.next().unwrap_or("").to_string();
    let user_agent = lines
        .filter_map(|l| l.split_once(':'))
        .find(|(name, _)| name.trim().eq_ignore_ascii_case("user-agent"))
        .map(|(_, value)| value.trim().to_string());
    let (answer, clock) = {
        let mut state = state.lock().unwrap_or_else(|e| e.into_inner());
        let path = target.trim_start_matches('/');
        let set = state.answer.as_ref().or(state.answers.get(path)).cloned();
        let answer = set.unwrap_or_else(|| {
            let body = if path == POINTER_PATH {
                let pointer = state.pointer.unwrap_or_else(|| state.newest());
                Some(json!({ "sequence": pointer }))
            } else {
                number_of(&target).and_then(|number| state.file(number))
            };
            match body {
                Some(body) => FakeAnswer::Body(body.to_string()),
                None => FakeAnswer::Status(404),
            }
        });
        state.requests.push(FakeRequest {
            method,
            target,
            user_agent,
        });
        (answer, state.clock)
    };
    let (status, mut headers, body) = match answer {
        FakeAnswer::Hang => {
            // Hold the connection open until the client gives up.
            let _ = stream.read(&mut [0u8; 1]).await;
            return;
        }
        FakeAnswer::Body(body) => (200, String::new(), body),
        FakeAnswer::Status(code) => (code, String::new(), "{}".into()),
        FakeAnswer::Blocked {
            status,
            retry_after,
        } => (
            status,
            format!("Retry-After: {retry_after}\r\n"),
            r#"{"error":"temporarily_blocked"}"#.into(),
        ),
    };
    if let Some(clock) = clock {
        headers += &format!("Date: {}\r\n", httpdate::fmt_http_date(clock));
    }
    let response = format!(
        "HTTP/1.1 {status} Fake\r\nContent-Type: application/json\r\n{headers}Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let _ = stream.write_all(response.as_bytes()).await;
    let _ = stream.shutdown().await;
}

/// The number whose file `target` asks for.
fn number_of(target: &str) -> Option<u64> {
    let number = target
        .trim_start_matches('/')
        .strip_prefix("ephemeral/")?
        .strip_suffix(".json")?;
    number.parse().ok()
}

fn unix_seconds(at: SystemTime) -> u64 {
    at.duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}
