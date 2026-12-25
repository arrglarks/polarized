//! ESI's public routes, asked through the [`Poller`]'s client: the same
//! user agent, compatibility date and error-limit pause as polling, and
//! never a token. Over the clear net, never Tor (ADR 0014).
//!
//! - [`Poller::affiliations`]: characters' corporations and alliances
//!   (`POST /characters/affiliation`, 1–1000 IDs per request). One invalid ID
//!   makes the whole request a 400 (and uses up an ESI error), so on a 400
//!   the IDs are asked again one by one and the invalid ones reported apart.
//! - [`Poller::names`]: names for corporation and alliance IDs
//!   (`POST /universe/names`).
//! - [`Poller::resolve_name`]: the corporations and alliances with exactly a
//!   given name (`POST /universe/ids`). Public ESI has no name search.

use std::fmt;
use std::time::SystemTime;

use reqwest::StatusCode;
use reqwest::header::{ACCEPT, HeaderMap, RETRY_AFTER};
use serde::Deserialize;

use super::{
    COMPATIBILITY_DATE, DEFAULT_RETRY, ERROR_LIMIT_FLOOR, Poller, cache_time, header, seconds,
};

/// The most IDs `/characters/affiliation` takes in one request.
pub const MAX_AFFILIATION_IDS: usize = 1000;

/// A character's corporation and alliance, as ESI reported them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub struct Affiliation {
    pub character_id: u64,
    pub corporation_id: u32,
    pub alliance_id: Option<u32>,
}

/// What [`Poller::affiliations`] found.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Affiliations {
    /// Every valid character asked about, in the order asked.
    pub found: Vec<Affiliation>,
    /// The IDs ESI refused as invalid.
    pub invalid: Vec<u64>,
    /// When ESI's cached answer expires: the earliest `Expires` among the
    /// answers, measured against the `now` passed in. `None` if ESI gave
    /// none.
    pub expires: Option<SystemTime>,
}

/// Whether an [`Entity`] is a character, a corporation or an alliance.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum EntityKind {
    Character,
    Corporation,
    Alliance,
}

/// A character, corporation or alliance with its name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entity {
    pub id: u32,
    pub kind: EntityKind,
    pub name: String,
}

/// Why a public lookup failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PublicEsiError {
    /// ESI couldn't be reached, answered with an error, or is paused for
    /// the error limit. Try again from `retry_at`.
    Unreachable { retry_at: SystemTime },
    /// ESI refused the request as invalid (such as an unknown ID for
    /// `/universe/names`).
    Refused,
}

impl fmt::Display for PublicEsiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unreachable { .. } => f.write_str("EVE servers unreachable"),
            Self::Refused => f.write_str("ESI refused the request"),
        }
    }
}

impl std::error::Error for PublicEsiError {}

/// One public request's outcome.
enum Answer {
    Ok(reqwest::Response, HeaderMap),
    /// A 400 or 404: the request itself was refused.
    Refused,
}

impl Poller {
    /// Looks up the corporation and alliance of every character in
    /// `character_ids`, as of `now`, in requests of up to
    /// [`MAX_AFFILIATION_IDS`]. Callers pass one map's characters at a time;
    /// lookups for different maps are never merged.
    pub async fn affiliations(
        &self,
        character_ids: &[u64],
        now: SystemTime,
    ) -> Result<Affiliations, PublicEsiError> {
        let mut result = Affiliations::default();
        for batch in character_ids.chunks(MAX_AFFILIATION_IDS) {
            match self.affiliation_batch(batch, now).await? {
                Some((found, expires)) => result.add(found, expires),
                None => {
                    for id in batch {
                        match self.affiliation_batch(&[*id], now).await? {
                            Some((found, expires)) => result.add(found, expires),
                            None => result.invalid.push(*id),
                        }
                    }
                }
            }
        }
        Ok(result)
    }

    /// The names of characters, corporations and alliances `ids` (others,
    /// such as systems, are left out). ESI refuses the whole
    /// request if any ID is unknown ([`PublicEsiError::Refused`]).
    pub async fn names(&self, ids: &[u32]) -> Result<Vec<Entity>, PublicEsiError> {
        #[derive(Deserialize)]
        struct Named {
            category: String,
            id: u32,
            name: String,
        }
        let now = SystemTime::now();
        let Answer::Ok(response, _) = self.post_public("universe/names", ids, now).await? else {
            return Err(PublicEsiError::Refused);
        };
        let named: Vec<Named> = response.json().await.map_err(|_| unreachable(now))?;
        Ok(named
            .into_iter()
            .filter_map(|n| {
                let kind = match n.category.as_str() {
                    "character" => EntityKind::Character,
                    "corporation" => EntityKind::Corporation,
                    "alliance" => EntityKind::Alliance,
                    _ => return None,
                };
                Some(Entity {
                    id: n.id,
                    kind,
                    name: n.name,
                })
            })
            .collect())
    }

    /// The corporations, alliances and characters named exactly `name` (as
    /// ESI matches names), in that order. Empty if there are none.
    pub async fn resolve_name(&self, name: &str) -> Result<Vec<Entity>, PublicEsiError> {
        #[derive(Deserialize)]
        struct IdName {
            id: u32,
            name: String,
        }
        #[derive(Deserialize)]
        struct Ids {
            #[serde(default)]
            corporations: Vec<IdName>,
            #[serde(default)]
            alliances: Vec<IdName>,
            #[serde(default)]
            characters: Vec<IdName>,
        }
        let now = SystemTime::now();
        let Answer::Ok(response, _) = self.post_public("universe/ids", &[name], now).await? else {
            return Err(PublicEsiError::Refused);
        };
        let ids: Ids = response.json().await.map_err(|_| unreachable(now))?;
        let tag = |kind| {
            move |n: IdName| Entity {
                id: n.id,
                kind,
                name: n.name,
            }
        };
        Ok(ids
            .corporations
            .into_iter()
            .map(tag(EntityKind::Corporation))
            .chain(ids.alliances.into_iter().map(tag(EntityKind::Alliance)))
            .chain(ids.characters.into_iter().map(tag(EntityKind::Character)))
            .collect())
    }

    /// One `/characters/affiliation` request: `None` on a 400.
    async fn affiliation_batch(
        &self,
        ids: &[u64],
        now: SystemTime,
    ) -> Result<Option<(Vec<Affiliation>, Option<SystemTime>)>, PublicEsiError> {
        let Answer::Ok(response, headers) =
            self.post_public("characters/affiliation", ids, now).await?
        else {
            return Ok(None);
        };
        let found: Vec<Affiliation> = response.json().await.map_err(|_| unreachable(now))?;
        Ok(Some((found, cache_time(&headers).map(|t| now + t))))
    }

    /// POSTs `body` as JSON to the public route `route`, honouring and
    /// updating the error-limit pause shared with polling.
    async fn post_public(
        &self,
        route: &str,
        body: &(impl serde::Serialize + ?Sized),
        now: SystemTime,
    ) -> Result<Answer, PublicEsiError> {
        if let Some(until) = self.state.lock().await.health.paused_until
            && now < until
        {
            return Err(PublicEsiError::Unreachable { retry_at: until });
        }
        let url = self.config.base_url.join(route).expect("a valid route");
        let response = self
            .http
            .post(url)
            .header("X-Compatibility-Date", COMPATIBILITY_DATE)
            .header(ACCEPT, "application/json")
            .json(body)
            .send()
            .await
            .map_err(|_| unreachable(now))?;
        let status = response.status();
        let headers = response.headers().clone();
        let remain =
            header(&headers, "x-esi-error-limit-remain").and_then(|v| v.parse::<u32>().ok());
        let reset = seconds(&headers, "x-esi-error-limit-reset").unwrap_or(DEFAULT_RETRY);
        if status.as_u16() == 420 {
            let wait = seconds(&headers, RETRY_AFTER.as_str()).unwrap_or(reset);
            return Err(self.pause(now + wait).await);
        }
        if remain.is_some_and(|r| r <= ERROR_LIMIT_FLOOR) {
            self.pause(now + reset).await;
        }
        match status {
            s if s.is_success() => Ok(Answer::Ok(response, headers)),
            StatusCode::BAD_REQUEST | StatusCode::NOT_FOUND => Ok(Answer::Refused),
            _ => {
                let wait = seconds(&headers, RETRY_AFTER.as_str()).unwrap_or(DEFAULT_RETRY);
                Err(PublicEsiError::Unreachable {
                    retry_at: now + wait,
                })
            }
        }
    }

    /// Pauses every ESI request, polling included, until `until`.
    async fn pause(&self, until: SystemTime) -> PublicEsiError {
        let mut state = self.state.lock().await;
        state.health.paused_until = Some(state.health.paused_until.map_or(until, |p| p.max(until)));
        PublicEsiError::Unreachable { retry_at: until }
    }
}

impl Affiliations {
    fn add(&mut self, found: Vec<Affiliation>, expires: Option<SystemTime>) {
        self.found.extend(found);
        if let Some(expires) = expires {
            self.expires = Some(self.expires.map_or(expires, |e| e.min(expires)));
        }
    }
}

fn unreachable(now: SystemTime) -> PublicEsiError {
    PublicEsiError::Unreachable {
        retry_at: now + DEFAULT_RETRY,
    }
}
