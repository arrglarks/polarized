//! A gated map's dropped peers (spec #185 §6.2-6.4, ADR 0014).
//!
//! A known peer refused or dropped because none of its characters is
//! allowed (`NotAllowed`) stays a known peer, but:
//! - it is dialed again only once its characters' checks go stale
//!   ([`DROPPED_REDIAL`]), and at most once an hour after that;
//! - it is left out of this member's invites;
//! - after [`FORGET_AFTER`] of `NotAllowed` without a break, it is forgotten.
//!   The time between two `NotAllowed` refusals only counts if nothing else
//!   (unreachable, `Unverifiable`, a bad token) came between them, and a
//!   pass clears it all.
//!
//! On the other side, a member whose characters a peer refused or dropped
//! as `NotAllowed` keeps that peer, never forgets it, and dials it again at
//! most once an hour, so it gets back in once a character rejoins an
//! allowed corporation.
//!
//! None of this keeps anyone out: the gate does. It spares dials and
//! invitees' dials that would be refused anyway.
//!
//! The state is kept in `map.json` ([`GateDrops`]) so it survives restarts.
//! Times are the gate services' wall clock, in Unix milliseconds.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use polarized_store::{DroppedPeerRecord, GateDrops};

use crate::affiliation::AFFILIATION_FRESH_FOR;
use crate::network::REDIAL_INTERVAL;

/// How long a dropped peer waits before it is dialed again: until its
/// characters' checks go stale, and at most once this often.
pub const DROPPED_REDIAL: Duration = AFFILIATION_FRESH_FOR;

/// How long a known peer stays known while `NotAllowed` without a break.
pub const FORGET_AFTER: Duration = Duration::from_secs(7 * 24 * 60 * 60);

/// A known peer this member dropped or refused because none of its
/// characters is allowed ([`Member::dropped_peers`](crate::Member::dropped_peers)).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DroppedPeer {
    /// The peer's gate characters when it was last refused.
    pub characters: Vec<u64>,
    /// When this member dials it again.
    pub retry_at: SystemTime,
    /// How long it has been `NotAllowed` without a break. It is forgotten
    /// at [`FORGET_AFTER`].
    pub not_allowed_for: Duration,
}

impl From<&DroppedPeerRecord> for DroppedPeer {
    fn from(record: &DroppedPeerRecord) -> Self {
        Self {
            characters: record.characters.clone(),
            retry_at: from_millis(record.retry_at),
            not_allowed_for: Duration::from_millis(record.not_allowed_for),
        }
    }
}

/// How one contact with a known peer of a gated map ended, for the
/// bookkeeping here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Contact {
    /// It passed the gate, and so did this member.
    Passed,
    /// This member refused or dropped it: none of `characters` is allowed.
    /// Their checks are fresh until `fresh_until`, if any was cached.
    NotAllowed {
        characters: Vec<u64>,
        fresh_until: Option<SystemTime>,
    },
    /// It refused or dropped this member's characters as not allowed.
    DroppedUs,
    /// Anything else: unreachable, `Unverifiable`, a bad token, another
    /// refusal.
    Other,
}

/// What a contact means for the peer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Verdict {
    /// Keep it.
    Keep,
    /// It has been `NotAllowed` for [`FORGET_AFTER`]: forget it.
    Forget,
}

/// Records a contact with `peer` at `now`. `dialed` is whether this member
/// dialed it, which counts as one of its at most hourly redials.
pub(crate) fn record(
    drops: &mut GateDrops,
    peer: &str,
    contact: Contact,
    dialed: bool,
    now: SystemTime,
) -> Verdict {
    let now_ms = millis(now);
    let in_an_hour = millis(now + DROPPED_REDIAL);
    match contact {
        Contact::Passed => {
            drops.dropped.remove(peer);
            drops.dropped_by.remove(peer);
        }
        Contact::NotAllowed {
            characters,
            fresh_until,
        } => {
            let entry = drops.dropped.entry(peer.to_owned()).or_default();
            if entry.counting {
                entry.not_allowed_for += now_ms.saturating_sub(entry.not_allowed_at);
            }
            entry.not_allowed_at = now_ms;
            entry.counting = true;
            if !characters.is_empty() {
                entry.characters = characters;
            }
            let stale_at = fresh_until.map_or(in_an_hour, millis);
            entry.retry_at = stale_at.max(millis(now + REDIAL_INTERVAL));
            if entry.not_allowed_for >= millis_of(FORGET_AFTER) {
                drops.dropped.remove(peer);
                return Verdict::Forget;
            }
        }
        Contact::DroppedUs => {
            drops.dropped_by.insert(peer.to_owned(), in_an_hour);
            if let Some(entry) = drops.dropped.get_mut(peer) {
                entry.counting = false;
            }
        }
        Contact::Other => {
            if let Some(entry) = drops.dropped.get_mut(peer) {
                entry.counting = false;
                if dialed {
                    entry.retry_at = in_an_hour;
                }
            }
            if dialed && let Some(retry_at) = drops.dropped_by.get_mut(peer) {
                *retry_at = in_an_hour;
            }
        }
    }
    Verdict::Keep
}

/// When `peer` may be dialed again, if it is dropped on either side.
pub(crate) fn retry_at(drops: &GateDrops, peer: &str) -> Option<SystemTime> {
    let dropped = drops.dropped.get(peer).map(|d| d.retry_at);
    let dropped_by = drops.dropped_by.get(peer).copied();
    dropped.max(dropped_by).map(from_millis)
}

fn millis(at: SystemTime) -> u64 {
    at.duration_since(UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

fn millis_of(d: Duration) -> u64 {
    u64::try_from(d.as_millis()).unwrap_or(u64::MAX)
}

pub(crate) fn from_millis(ms: u64) -> SystemTime {
    UNIX_EPOCH + Duration::from_millis(ms)
}
