//! The fake ESI's public routes, which need no token: characters'
//! affiliations (`POST /characters/affiliation`), names for IDs
//! (`POST /universe/names`) and IDs for exact names (`POST /universe/ids`).

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::time::{Duration, SystemTime};

use super::esi::Response;
use crate::http;

/// How long ESI caches `/characters/affiliation` (its `x-cache-age`).
pub const AFFILIATION_CACHE: u64 = 3600;

/// A corporation or alliance the fake knows by name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FakeCategory {
    Character,
    Corporation,
    Alliance,
}

impl FakeCategory {
    fn as_str(self) -> &'static str {
        match self {
            Self::Character => "character",
            Self::Corporation => "corporation",
            Self::Alliance => "alliance",
        }
    }
}

/// One request to a public route.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublicRequest {
    /// The path, such as `/characters/affiliation`.
    pub path: String,
    /// The JSON body as sent.
    pub body: serde_json::Value,
    /// Header names in lower case.
    pub headers: BTreeMap<String, String>,
}

impl PublicRequest {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.get(name).map(String::as_str)
    }

    /// The body's IDs, for `/characters/affiliation` and `/universe/names`.
    pub fn ids(&self) -> Vec<u64> {
        self.body
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(serde_json::Value::as_u64)
            .collect()
    }
}

#[derive(Debug, Default)]
pub(super) struct PublicState {
    /// Character -> corporation and alliance.
    pub affiliations: BTreeMap<u64, (u32, Option<u32>)>,
    /// Characters `/characters/affiliation` leaves out of its answers.
    pub left_out: BTreeSet<u64>,
    /// ID -> category and name.
    pub names: BTreeMap<u64, (FakeCategory, String)>,
    pub requests: Vec<PublicRequest>,
    /// Statuses to answer the next public requests with, in order.
    pub scripted: VecDeque<u16>,
    /// While down, every public route answers 503.
    pub down: bool,
}

/// Answers a public route, or `None` if the request isn't one.
pub(super) fn serve(
    state: &mut PublicState,
    request: &http::Request,
    error_limit: (u32, u32),
) -> Option<Response> {
    let path = request.path();
    if request.method != "POST"
        || !matches!(
            path,
            "/characters/affiliation" | "/universe/names" | "/universe/ids"
        )
    {
        return None;
    }
    let body: serde_json::Value =
        serde_json::from_slice(&request.body).unwrap_or(serde_json::Value::Null);
    let recorded = PublicRequest {
        path: path.to_string(),
        body: body.clone(),
        headers: request.headers.iter().cloned().collect(),
    };
    state.requests.push(recorded.clone());

    let now = SystemTime::now();
    let mut headers = vec![
        ("Content-Type".to_string(), "application/json".to_string()),
        ("Date".to_string(), httpdate::fmt_http_date(now)),
        (
            "X-ESI-Error-Limit-Remain".to_string(),
            error_limit.0.to_string(),
        ),
        (
            "X-ESI-Error-Limit-Reset".to_string(),
            error_limit.1.to_string(),
        ),
    ];
    let error = |status: &'static str, headers| Response {
        status,
        headers,
        body: r#"{"error":"fake"}"#.into(),
    };
    if state.down {
        return Some(error("503 Service Unavailable", headers));
    }
    if let Some(status) = state.scripted.pop_front() {
        return Some(error(super::esi::status_line(status), headers));
    }
    if request.header("x-compatibility-date").is_none() {
        return Some(error("400 Bad Request", headers));
    }
    match path {
        "/characters/affiliation" => {
            let ids = recorded.ids();
            if ids.is_empty() || ids.len() > 1000 || ids.len() != body_len(&body) {
                return Some(error("400 Bad Request", headers));
            }
            let mut answer = Vec::new();
            for id in ids {
                if state.left_out.contains(&id) {
                    continue;
                }
                // One unknown ID makes the whole batch a 400, as on ESI.
                let Some((corp, alliance)) = state.affiliations.get(&id) else {
                    return Some(error("400 Bad Request", headers));
                };
                let mut entry = serde_json::json!({
                    "character_id": id,
                    "corporation_id": corp,
                });
                if let Some(alliance) = alliance {
                    entry["alliance_id"] = (*alliance).into();
                }
                answer.push(entry);
            }
            headers.push((
                "Expires".into(),
                httpdate::fmt_http_date(now + Duration::from_secs(AFFILIATION_CACHE)),
            ));
            Some(ok(headers, serde_json::Value::Array(answer)))
        }
        "/universe/names" => {
            let ids = recorded.ids();
            if ids.is_empty() || ids.len() != body_len(&body) {
                return Some(error("400 Bad Request", headers));
            }
            let mut answer = Vec::new();
            for id in ids {
                // One unknown ID makes the whole batch a 404, as on ESI.
                let Some((category, name)) = state.names.get(&id) else {
                    return Some(error("404 Not Found", headers));
                };
                answer.push(serde_json::json!({
                    "category": category.as_str(),
                    "id": id,
                    "name": name,
                }));
            }
            Some(ok(headers, serde_json::Value::Array(answer)))
        }
        _ => {
            let names: Vec<&str> = body
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(serde_json::Value::as_str)
                .collect();
            if names.is_empty() {
                return Some(error("400 Bad Request", headers));
            }
            let mut answer = serde_json::Map::new();
            for wanted in names {
                for (id, (category, name)) in &state.names {
                    if !name.eq_ignore_ascii_case(wanted) {
                        continue;
                    }
                    let key = match category {
                        FakeCategory::Character => "characters",
                        FakeCategory::Corporation => "corporations",
                        FakeCategory::Alliance => "alliances",
                    };
                    answer
                        .entry(key)
                        .or_insert_with(|| serde_json::Value::Array(vec![]))
                        .as_array_mut()
                        .expect("an array")
                        .push(serde_json::json!({ "id": id, "name": name }));
                }
            }
            Some(ok(headers, serde_json::Value::Object(answer)))
        }
    }
}

fn body_len(body: &serde_json::Value) -> usize {
    body.as_array().map_or(usize::MAX, Vec::len)
}

fn ok(headers: Vec<(String, String)>, body: serde_json::Value) -> Response {
    Response {
        status: "200 OK",
        headers,
        body: body.to_string(),
    }
}
