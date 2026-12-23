//! A fake GitHub (feature `fake`): it serves the latest-release route with
//! the tag a test chose, or a failure or junk. No test calls the live API.

use std::net::Ipv4Addr;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use semver::Version;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::task::JoinHandle;
use url::Url;

use crate::{LATEST_PATH, ReleasesConfig};

/// How long [`FakeGitHub::config`]'s requests wait before timing out.
pub const FAKE_TIMEOUT: Duration = Duration::from_millis(500);

/// What the fake answers the next requests with.
#[derive(Debug, Clone)]
pub enum FakeAnswer {
    /// A 200 with this body.
    Body(String),
    /// A 200 with this body, after this long.
    Late(Duration, String),
    /// This status with an empty JSON body.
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
    /// Each header's name, in lower case, and value.
    pub headers: Vec<(String, String)>,
}

impl FakeRequest {
    /// The value of header `name` (in lower case), if it was sent.
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, value)| value.as_str())
    }
}

#[derive(Debug)]
struct State {
    answer: FakeAnswer,
    requests: Vec<FakeRequest>,
}

/// A fake GitHub on 127.0.0.1, until dropped.
pub struct FakeGitHub {
    url: Url,
    state: Arc<Mutex<State>>,
    server: JoinHandle<()>,
}

impl FakeGitHub {
    /// Starts it, with no release published yet (a 404, as GitHub's).
    pub async fn start() -> Self {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
            .await
            .expect("the fake GitHub binds");
        let port = listener.local_addr().expect("a bound address").port();
        let state = Arc::new(Mutex::new(State {
            answer: FakeAnswer::Status(404),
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

    /// A config for it, in which version `running` runs, that checks at
    /// once and times out after [`FAKE_TIMEOUT`].
    pub fn config(&self, running: &str) -> ReleasesConfig {
        ReleasesConfig {
            base_url: self.url.clone(),
            timeout: FAKE_TIMEOUT,
            first_check_after: Duration::ZERO,
            running: Version::parse(running).expect("a version"),
        }
    }

    /// Publishes a release tagged `tag`, with fields as GitHub sends them.
    /// Its `html_url` leads elsewhere: nothing may open it.
    pub fn publish(&self, tag: &str) {
        self.answer(FakeAnswer::Body(release(tag)));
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

/// The release tagged `tag`, as [`FakeGitHub::publish`] sends it.
pub fn release(tag: &str) -> String {
    format!(
        r#"{{"id":1,"tag_name":"{tag}","name":"Polarized","draft":false,"prerelease":false,"html_url":"https://example.com/not-this","assets":[]}}"#
    )
}

impl Drop for FakeGitHub {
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
    let headers = lines
        .filter_map(|l| l.split_once(':'))
        .map(|(name, value)| (name.trim().to_ascii_lowercase(), value.trim().to_string()))
        .collect();
    let known = method == "GET" && target == format!("/{LATEST_PATH}");
    let answer = {
        let mut state = state.lock().unwrap_or_else(|e| e.into_inner());
        state.requests.push(FakeRequest {
            method,
            target,
            headers,
        });
        state.answer.clone()
    };
    let (status, body) = match answer {
        _ if !known => (404, "{}".to_string()),
        FakeAnswer::Hang => {
            // Hold the connection open until the client gives up.
            let _ = stream.read(&mut [0u8; 1]).await;
            return;
        }
        FakeAnswer::Status(code) => (code, "{}".to_string()),
        FakeAnswer::Body(body) => (200, body),
        FakeAnswer::Late(delay, body) => {
            tokio::time::sleep(delay).await;
            (200, body)
        }
    };
    let response = format!(
        "HTTP/1.1 {status} Fake\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let _ = stream.write_all(response.as_bytes()).await;
    let _ = stream.shutdown().await;
}
