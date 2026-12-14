//! A fake EVE-Scout server (feature `fake`), like `polarized_esi::fake`'s
//! ESI: it serves `GET /v2/public/signatures` with the entries and
//! `Expires` header a test chose, or a failure, junk or an empty list. No
//! test calls the live API.

use std::net::Ipv4Addr;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, SystemTime};

use polarized_core::Timestamp;
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::task::JoinHandle;
use url::Url;

use crate::{EveScoutConfig, FEED_PATH};

/// Thera's system ID: one of EVE-Scout's hubs.
pub const THERA: u32 = 31_000_005;
/// Turnur's system ID: the other hub.
pub const TURNUR: u32 = 30_002_086;

/// How long [`FakeEveScout::config`]'s requests wait before timing out.
pub const FAKE_TIMEOUT: Duration = Duration::from_millis(500);

/// One entry as the fake lists it. [`FakeEntry::new`] fills in a valid,
/// live entry; tests change fields to make it otherwise.
#[derive(Debug, Clone, PartialEq)]
pub struct FakeEntry {
    /// Sent as a JSON string, as the live feed does.
    pub id: String,
    pub out_system_id: u32,
    pub out_signature: String,
    pub in_system_id: u32,
    pub in_signature: String,
    pub wh_type: String,
    pub wh_exits_outward: bool,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
    pub expires_at: Timestamp,
}

impl FakeEntry {
    /// A valid entry from Thera (`ABC-<id>` there) to `far` (`XYZ-<id>`
    /// there) through an E587 on Thera's side, scanned an hour before
    /// `now` and expiring 17 hours after that.
    pub fn new(id: u64, far: u32, now: SystemTime) -> Self {
        let created = timestamp(now) - 3_600_000;
        Self {
            id: id.to_string(),
            out_system_id: THERA,
            out_signature: format!("ABC-{:03}", id % 1000),
            in_system_id: far,
            in_signature: format!("XYZ-{:03}", id % 1000),
            wh_type: "E587".into(),
            wh_exits_outward: true,
            created_at: Timestamp(created),
            updated_at: Timestamp(created),
            expires_at: Timestamp(created + 17 * 3_600_000),
        }
    }

    /// The entry as the live feed sends it, with the fields the import
    /// ignores too.
    pub fn to_json(&self) -> Value {
        json!({
            "id": self.id,
            "created_at": rfc3339(self.created_at),
            "created_by_id": 90000001,
            "created_by_name": "Some Scout",
            "updated_at": rfc3339(self.updated_at),
            "completed_at": rfc3339(self.updated_at),
            "completed": true,
            "wh_exits_outward": self.wh_exits_outward,
            "wh_type": self.wh_type,
            "max_ship_size": "xlarge",
            "expires_at": rfc3339(self.expires_at),
            "remaining_hours": 4,
            "signature_type": "wormhole",
            "out_system_id": self.out_system_id,
            "out_system_name": "Thera",
            "out_signature": self.out_signature,
            "in_system_id": self.in_system_id,
            "in_system_class": "c4",
            "in_system_name": "J150625",
            "in_region_id": 11000022,
            "in_region_name": "D-R00022",
            "in_signature": self.in_signature,
        })
    }
}

/// What the fake answers the next requests with.
#[derive(Debug, Clone)]
pub enum FakeAnswer {
    /// A 200 with this body and, if given, this `Expires`.
    Body {
        body: String,
        expires: Option<SystemTime>,
    },
    /// This status with an empty JSON error body.
    Status(u16),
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

#[derive(Debug)]
struct State {
    answer: FakeAnswer,
    requests: Vec<FakeRequest>,
}

/// A fake EVE-Scout on 127.0.0.1, until dropped.
pub struct FakeEveScout {
    url: Url,
    state: Arc<Mutex<State>>,
    server: JoinHandle<()>,
}

impl FakeEveScout {
    /// Starts it, listing no entries yet (an empty list: a failed poll).
    pub async fn start() -> Self {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
            .await
            .expect("the fake EVE-Scout binds");
        let port = listener.local_addr().expect("a bound address").port();
        let state = Arc::new(Mutex::new(State {
            answer: FakeAnswer::Body {
                body: "[]".into(),
                expires: Some(SystemTime::now()),
            },
            requests: Vec::new(),
        }));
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

    /// A config for it, timing out after [`FAKE_TIMEOUT`].
    pub fn config(&self) -> EveScoutConfig {
        EveScoutConfig {
            base_url: self.url(),
            timeout: FAKE_TIMEOUT,
        }
    }

    /// Lists `entries`, with `Expires` = `generated_at` + 300 s.
    pub fn list(&self, entries: &[FakeEntry], generated_at: SystemTime) {
        let body = Value::Array(entries.iter().map(FakeEntry::to_json).collect());
        self.list_json(&body, Some(generated_at + Duration::from_secs(300)));
    }

    /// Serves `body` as the list, with `expires` as `Expires`.
    pub fn list_json(&self, body: &Value, expires: Option<SystemTime>) {
        self.answer(FakeAnswer::Body {
            body: body.to_string(),
            expires,
        });
    }

    /// Answers every request from now on with `answer`.
    pub fn answer(&self, answer: FakeAnswer) {
        self.lock().answer = answer;
    }

    /// Every request so far.
    pub fn requests(&self) -> Vec<FakeRequest> {
        self.lock().requests.clone()
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }
}

impl Drop for FakeEveScout {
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
    let answer = {
        let mut state = state.lock().unwrap_or_else(|e| e.into_inner());
        state.requests.push(FakeRequest {
            method: method.clone(),
            target: target.clone(),
            user_agent,
        });
        state.answer.clone()
    };
    let (status, headers, body) = if method != "GET" || target != format!("/{FEED_PATH}") {
        ("404 Not Found".to_string(), String::new(), "{}".to_string())
    } else {
        match answer {
            FakeAnswer::Hang => {
                // Hold the connection open until the client gives up.
                let _ = stream.read(&mut [0u8; 1]).await;
                return;
            }
            FakeAnswer::Status(code) => (format!("{code} Fake"), String::new(), "{}".into()),
            FakeAnswer::Body { body, expires } => {
                let expires = expires
                    .map(|e| format!("Expires: {}\r\n", httpdate::fmt_http_date(e)))
                    .unwrap_or_default();
                (
                    "200 OK".into(),
                    format!("{expires}Cache-Control: public, max-age=300\r\n"),
                    body,
                )
            }
        }
    };
    let response = format!(
        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\n{headers}Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let _ = stream.write_all(response.as_bytes()).await;
    let _ = stream.shutdown().await;
}

fn timestamp(at: SystemTime) -> i64 {
    at.duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

fn rfc3339(at: Timestamp) -> String {
    let time = SystemTime::UNIX_EPOCH + Duration::from_millis(at.0.max(0) as u64);
    humantime::format_rfc3339_millis(time).to_string()
}
