//! A gated map's access policy (ADR 0014).

use std::fmt;

use serde::{Deserialize, Serialize};

/// The corporations and alliances a gated map allows: 1 to
/// [`AccessPolicy::MAX_IDS`] IDs in total, each list sorted ascending with
/// no duplicates.
///
/// It is part of the map's identity: it travels in invite v2 and is mixed
/// into the handshake key, in its one canonical byte form
/// ([`to_bytes`](Self::to_bytes)). It is kept in each member's local map
/// record and never in the shared document. Deserialising validates in the
/// same way as [`AccessPolicy::new`].
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "PolicyIds", into = "PolicyIds")]
pub struct AccessPolicy {
    corp_ids: Vec<u32>,
    alliance_ids: Vec<u32>,
}

#[derive(Serialize, Deserialize)]
struct PolicyIds {
    corp_ids: Vec<u32>,
    alliance_ids: Vec<u32>,
}

/// Why an access policy couldn't be made or read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InvalidAccessPolicy {
    /// No corporation or alliance at all.
    Empty,
    /// More than [`AccessPolicy::MAX_IDS`] IDs in total (this many).
    TooMany(usize),
    /// Read bytes with a list unsorted or holding a duplicate.
    NotCanonical,
    /// Read bytes that end too early.
    Truncated,
    /// Read bytes with more after the policy.
    TrailingBytes,
}

impl fmt::Display for InvalidAccessPolicy {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => f.write_str("an access policy needs at least one corp or alliance"),
            Self::TooMany(n) => write!(
                f,
                "an access policy holds at most {} corps and alliances, not {n}",
                AccessPolicy::MAX_IDS
            ),
            Self::NotCanonical => f.write_str("the access policy isn't sorted or has duplicates"),
            Self::Truncated => f.write_str("the access policy is cut off"),
            Self::TrailingBytes => f.write_str("unexpected data after the access policy"),
        }
    }
}

impl std::error::Error for InvalidAccessPolicy {}

impl AccessPolicy {
    /// The most corporation and alliance IDs a policy holds, together.
    pub const MAX_IDS: usize = 16;

    /// Sorts both lists and drops duplicates, then checks the count.
    pub fn new(
        mut corp_ids: Vec<u32>,
        mut alliance_ids: Vec<u32>,
    ) -> Result<Self, InvalidAccessPolicy> {
        for ids in [&mut corp_ids, &mut alliance_ids] {
            ids.sort_unstable();
            ids.dedup();
        }
        Self::checked(corp_ids, alliance_ids)
    }

    fn checked(corp_ids: Vec<u32>, alliance_ids: Vec<u32>) -> Result<Self, InvalidAccessPolicy> {
        match corp_ids.len() + alliance_ids.len() {
            0 => Err(InvalidAccessPolicy::Empty),
            n if n > Self::MAX_IDS => Err(InvalidAccessPolicy::TooMany(n)),
            _ => Ok(Self {
                corp_ids,
                alliance_ids,
            }),
        }
    }

    /// Ascending.
    pub fn corp_ids(&self) -> &[u32] {
        &self.corp_ids
    }

    /// Ascending.
    pub fn alliance_ids(&self) -> &[u32] {
        &self.alliance_ids
    }

    /// Whether a character in corporation `corp_id` (and alliance
    /// `alliance_id`, if its corp is in one) passes: its corp or its
    /// alliance is listed.
    pub fn passes(&self, corp_id: u32, alliance_id: Option<u32>) -> bool {
        self.corp_ids.binary_search(&corp_id).is_ok()
            || alliance_id.is_some_and(|a| self.alliance_ids.binary_search(&a).is_ok())
    }

    /// The canonical byte form: `corp_count: u8`, each corp ID as `u32` BE,
    /// `alliance_count: u8`, each alliance ID as `u32` BE.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(2 + 4 * (self.corp_ids.len() + self.alliance_ids.len()));
        for ids in [&self.corp_ids, &self.alliance_ids] {
            out.push(ids.len() as u8);
            for id in ids {
                out.extend_from_slice(&id.to_be_bytes());
            }
        }
        out
    }

    /// Reads exactly one policy in its canonical byte form.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, InvalidAccessPolicy> {
        let (policy, rest) = Self::read_prefix(bytes)?;
        if !rest.is_empty() {
            return Err(InvalidAccessPolicy::TrailingBytes);
        }
        Ok(policy)
    }

    /// Reads a policy in its canonical byte form from the start of `bytes`
    /// and returns it with the bytes after it. Anything non-canonical
    /// (unsorted, duplicated, empty, oversized) is rejected, so each policy
    /// has exactly one byte form.
    pub fn read_prefix(bytes: &[u8]) -> Result<(Self, &[u8]), InvalidAccessPolicy> {
        let (corp_ids, rest) = read_list(bytes)?;
        let (alliance_ids, rest) = read_list(rest)?;
        Ok((Self::checked(corp_ids, alliance_ids)?, rest))
    }
}

/// One count-prefixed list of strictly ascending `u32` BE IDs.
fn read_list(bytes: &[u8]) -> Result<(Vec<u32>, &[u8]), InvalidAccessPolicy> {
    let (&count, rest) = bytes.split_first().ok_or(InvalidAccessPolicy::Truncated)?;
    let count = usize::from(count);
    if count > AccessPolicy::MAX_IDS {
        return Err(InvalidAccessPolicy::TooMany(count));
    }
    let len = 4 * count;
    if rest.len() < len {
        return Err(InvalidAccessPolicy::Truncated);
    }
    let (body, rest) = rest.split_at(len);
    let ids: Vec<u32> = body
        .chunks_exact(4)
        .map(|c| u32::from_be_bytes(c.try_into().expect("4 bytes")))
        .collect();
    if ids.windows(2).any(|w| w[0] >= w[1]) {
        return Err(InvalidAccessPolicy::NotCanonical);
    }
    Ok((ids, rest))
}

impl TryFrom<PolicyIds> for AccessPolicy {
    type Error = InvalidAccessPolicy;

    fn try_from(ids: PolicyIds) -> Result<Self, Self::Error> {
        Self::new(ids.corp_ids, ids.alliance_ids)
    }
}

impl From<AccessPolicy> for PolicyIds {
    fn from(policy: AccessPolicy) -> Self {
        PolicyIds {
            corp_ids: policy.corp_ids,
            alliance_ids: policy.alliance_ids,
        }
    }
}
