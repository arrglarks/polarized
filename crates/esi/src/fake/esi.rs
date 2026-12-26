//! The fake ESI routes the fake SSO also serves: a character's location,
//! online status and ship, with ESI's cache headers, error-limit headers and
//! scripted failures.

use std::collections::{BTreeMap, VecDeque};
use std::time::{Duration, SystemTime};

use crate::http;

/// How long ESI caches each route (from its OpenAPI `x-cache-age`).
pub(super) const LOCATION_CACHE: u64 = 5;
pub(super) const SHIP_CACHE: u64 = 5;
pub(super) const ONLINE_CACHE: u64 = 60;

/// Where a fake character is, as ESI would report it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FakeCharacter {
    pub online: bool,
    pub solar_system_id: u32,
    /// The station it is docked in, if any.
    pub station_id: Option<u64>,
    pub ship_type_id: u32,
    pub ship_name: String,
}

impl FakeCharacter {
    /// Online, in space in `solar_system_id`, flying a Heron.
    pub fn in_space(solar_system_id: u32) -> Self {
        Self {
            online: true,
            solar_system_id,
            station_id: None,
            ship_type_id: 605,
            ship_name: "Scout".into(),
        }
    }
}

/// One ESI request the fake received.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EsiRequest {
    /// The path, such as `/characters/2112625428/location`.
    pub path: String,
    pub character_id: u64,
    /// `location`, `online` or `ship`.
    pub route: String,
    /// Header names in lower case.
    pub headers: BTreeMap<String, String>,
}

impl EsiRequest {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.get(name).map(String::as_str)
    }
}

/// A response the test wants instead of the real one.
#[derive(Debug, Clone)]
pub(super) struct Scripted {
    /// The only route it is for; `None` if the next request takes it,
    /// whatever it asks.
    pub route: Option<&'static str>,
    pub status: u16,
    pub retry_after: Option<u64>,
}

#[derive(Debug)]
pub(super) struct EsiState {
    pub characters: BTreeMap<u64, FakeCharacter>,
    pub requests: Vec<EsiRequest>,
    /// Per character, responses to send before the real ones.
    pub scripted: BTreeMap<u64, VecDeque<Scripted>>,
    /// The routes that answer 503 to everyone.
    pub down: Vec<&'static str>,
    /// `X-ESI-Error-Limit-Remain` and `-Reset`.
    pub error_limit: (u32, u32),
}

impl Default for EsiState {
    fn default() -> Self {
        Self {
            characters: BTreeMap::new(),
            requests: Vec::new(),
            scripted: BTreeMap::new(),
            down: Vec::new(),
            error_limit: (100, 60),
        }
    }
}

pub(super) struct Response {
    pub status: &'static str,
    pub headers: Vec<(String, String)>,
    pub body: String,
}

/// The character and the route a request is for, if its path is
/// `/characters/{id}/{route}`.
pub(super) fn asked(request: &http::Request) -> Option<(u64, String)> {
    let mut parts = request.path().strip_prefix("/characters/")?.split('/');
    let character_id: u64 = parts.next()?.parse().ok()?;
    let route = parts.next()?.to_string();
    if parts.next().is_some_and(|rest| !rest.is_empty())
        || !matches!(route.as_str(), "location" | "online" | "ship")
    {
        return None;
    }
    Some((character_id, route))
}

/// Answers `GET /characters/{id}/{route}`, or `None` if the path isn't one.
pub(super) fn serve(
    state: &mut EsiState,
    request: &http::Request,
    token_owner: impl Fn(&str) -> Option<u64>,
) -> Option<Response> {
    let (character_id, route) = asked(request)?;
    state.requests.push(EsiRequest {
        path: request.path().to_string(),
        character_id,
        route: route.clone(),
        headers: request.headers.iter().cloned().collect(),
    });

    let now = SystemTime::now();
    let mut headers = vec![
        ("Content-Type".to_string(), "application/json".to_string()),
        ("Date".to_string(), httpdate::fmt_http_date(now)),
        (
            "X-ESI-Error-Limit-Remain".to_string(),
            state.error_limit.0.to_string(),
        ),
        (
            "X-ESI-Error-Limit-Reset".to_string(),
            state.error_limit.1.to_string(),
        ),
    ];
    let error = |status, headers| Response {
        status,
        headers,
        body: r#"{"error":"fake"}"#.into(),
    };

    let queue = state.scripted.entry(character_id).or_default();
    let applies = |next: &Scripted| next.route.is_none_or(|only| only == route);
    if queue.front().is_some_and(applies)
        && let Some(scripted) = queue.pop_front()
    {
        if let Some(secs) = scripted.retry_after {
            headers.push(("Retry-After".into(), secs.to_string()));
        }
        return Some(error(status_line(scripted.status), headers));
    }
    if state.down.contains(&route.as_str()) {
        return Some(error(status_line(503), headers));
    }
    let authorised = request
        .header("authorization")
        .and_then(|v| v.strip_prefix("Bearer "))
        .and_then(&token_owner)
        == Some(character_id);
    if !authorised {
        return Some(error("401 Unauthorized", headers));
    }
    if request.header("x-compatibility-date").is_none() {
        return Some(error("400 Bad Request", headers));
    }
    let Some(character) = state.characters.get(&character_id) else {
        return Some(error("404 Not Found", headers));
    };
    let (body, cache) = match route.as_str() {
        "location" => {
            let mut body = serde_json::json!({ "solar_system_id": character.solar_system_id });
            if let Some(station) = character.station_id {
                body["station_id"] = station.into();
            }
            (body, LOCATION_CACHE)
        }
        "online" => (
            serde_json::json!({ "online": character.online, "logins": 9001 }),
            ONLINE_CACHE,
        ),
        _ => (
            serde_json::json!({
                "ship_type_id": character.ship_type_id,
                "ship_item_id": 1_000_000_000_000u64,
                "ship_name": character.ship_name,
            }),
            SHIP_CACHE,
        ),
    };
    let body = body.to_string();
    let etag = format!("\"{:016x}\"", fnv(&body));
    headers.push((
        "Expires".into(),
        httpdate::fmt_http_date(now + Duration::from_secs(cache)),
    ));
    headers.push(("ETag".into(), etag.clone()));
    if request.header("if-none-match") == Some(etag.as_str()) {
        return Some(Response {
            status: "304 Not Modified",
            headers,
            body: String::new(),
        });
    }
    Some(Response {
        status: "200 OK",
        headers,
        body,
    })
}

pub(super) fn status_line(status: u16) -> &'static str {
    match status {
        420 => "420 Enhance Your Calm",
        429 => "429 Too Many Requests",
        500 => "500 Internal Server Error",
        502 => "502 Bad Gateway",
        503 => "503 Service Unavailable",
        504 => "504 Gateway Timeout",
        401 => "401 Unauthorized",
        403 => "403 Forbidden",
        404 => "404 Not Found",
        _ => "400 Bad Request",
    }
}

/// A stable hash for ETags.
fn fnv(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    })
}
