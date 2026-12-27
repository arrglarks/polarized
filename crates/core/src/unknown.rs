//! Unknown systems: the far side of a wormhole signature no connection has
//! claimed yet. They are worked out on read and never stored (ADR 0009).

use crate::cascade::is_shown;
use crate::connection::{Connection, ConnectionId};
use crate::document::MapState;
use crate::hole::{is_listed, listed_as, with_merged_twin};
use crate::signature::{Signature, SignatureGroup, SignatureKey};
use crate::system::SystemId;
use crate::time::Timestamp;
use crate::wormhole::{HoleTypes, SystemClasses, seen_class, seen_expires_at};

/// Whether a connection's wormhole in `key`'s system claims `key`'s sig ID.
/// Collapsed and removed connections count: they keep claiming their
/// signatures (ADR 0009, ADR 0011). A connection founded on it (ADR 0010)
/// claims it the same way, until correcting that signature (a re-point,
/// "Unknown", a switch, or losing a conflicting claim) clears its end
/// (#597).
///
/// A hidden connection's claim lapses for a signature added after the
/// connection was hidden ([`holds_claim`]).
pub fn is_claimed(state: &MapState, key: &SignatureKey) -> bool {
    state
        .connections
        .values()
        .any(|c| holds_claim(state, c, key))
}

/// Whether connection `c`'s wormhole in `key`'s system claims `key`.
///
/// A connection that isn't shown keeps claiming its signatures (ADR 0011),
/// except one that was added after it was hidden: when a cascade removal
/// deletes a signature and it is pasted again, it is a new sighting that
/// the removed hole doesn't stand for. It then stands for an unknown system
/// that "Leads to" can name. Nothing is written for this, so undo, a merge
/// or adding the connection back finds its claim as it was: once the
/// connection is shown again, its claim holds.
pub fn holds_claim(state: &MapState, c: &Connection, key: &SignatureKey) -> bool {
    let holds = c
        .wormhole_in(key.system_id)
        .is_some_and(|w| w.sig_id == Some(key.sig_id));
    holds && !lapsed(state, c, key)
}

/// Whether hidden connection `c`'s claim on `key` lapsed: the signature was
/// added after the earliest mark that hides `c`, its own or an end's.
fn lapsed(state: &MapState, c: &Connection, key: &SignatureKey) -> bool {
    if is_shown(state, c) {
        return false;
    }
    let system_mark = |id: SystemId| state.systems.get(&id).and_then(|s| s.removed_at);
    let hidden_at = [
        c.removed_at,
        system_mark(c.id.low()),
        system_mark(c.id.high()),
    ]
    .into_iter()
    .flatten()
    .min();
    match (hidden_at, state.signatures.get(key)) {
        (Some(hidden_at), Some(sig)) => sig.created_at > hidden_at,
        _ => false,
    }
}

/// The connections on the map that claim signature `key` through their
/// wormhole in its system (spec #100 §9.2), ordered by ID: shown ones only,
/// collapsed included. A hole the view shows as two entries (ADR 0010)
/// counts once, by its signature-keyed ID. Two or more is a conflicting
/// claim; a signature claimed only by removed connections has none but is
/// still claimed ([`is_claimed`]).
pub fn claimants(state: &MapState, key: &SignatureKey) -> Vec<ConnectionId> {
    let listed: std::collections::BTreeSet<ConnectionId> = state
        .connections
        .values()
        .filter(|c| is_shown(state, c))
        .filter(|c| {
            c.wormhole_in(key.system_id)
                .is_some_and(|w| w.sig_id == Some(key.sig_id))
        })
        .map(|c| listed_as(state, c.id))
        .collect();
    listed.into_iter().collect()
}

/// Whether signature `key` is a conflicting claim (spec #100 §9): two or
/// more [`claimants`].
pub fn is_conflicting(state: &MapState, key: &SignatureKey) -> bool {
    claimants(state, key).len() > 1
}

/// The signatures that stand for an unknown system, ordered by key: every
/// one in the Wormhole group that no connection has claimed.
pub fn unknown_systems(state: &MapState) -> impl Iterator<Item = &Signature> {
    state
        .signatures
        .iter()
        .filter(|(key, sig)| sig.group == SignatureGroup::Wormhole && !is_claimed(state, key))
        .map(|(_, sig)| sig)
}

/// The unknown systems a jump from `from` to `to` at `at` may have gone
/// through (spec #100 §4.1), ordered by key: those in `from` that are not
/// expired at `at` and whose class is `to`'s, or that have no class and
/// whose hole type is a K162 or unknown. Expiry and class come from what was
/// seen on the signature alone: nothing inferred (#258) tells unknown
/// systems apart here. A hole type static data doesn't know counts as
/// unknown; a known one whose far class it doesn't record leads nowhere
/// known, so it is no candidate.
pub fn jump_candidates(
    state: &MapState,
    from: SystemId,
    to: SystemId,
    at: Timestamp,
    data: &(impl HoleTypes + SystemClasses),
) -> Vec<SignatureKey> {
    let class = data.class_of(to);
    unknown_systems(state)
        .filter(|sig| sig.system_id == from && at < seen_expires_at(sig, data))
        .filter(|sig| match (seen_class(sig, data), &sig.hole_type) {
            (Some(target), _) => class == Some(target),
            (None, None) => true,
            (None, Some(t)) if t.is_k162() => true,
            // A type static data doesn't know counts as no type, as it does
            // for expiry.
            (None, Some(t)) => data.lookup(t).is_none(),
        })
        .map(|sig| SignatureKey {
            system_id: sig.system_id,
            sig_id: sig.sig_id,
        })
        .collect()
}

/// The signatures that may be the hole of connection `id` at its end in
/// `system`, for a claim suggestion (spec #100 §6.5), ordered by key: the
/// same filter as a jump's candidates ([`jump_candidates`] from `system` to
/// the far end) at `at`. Empty when that end of the hole the view shows
/// (`id` with its merged twin, ADR 0010) has a sig claimed or founded, when
/// `id` isn't shown, or when `system` isn't one of its ends.
pub fn end_candidates(
    state: &MapState,
    id: &ConnectionId,
    system: SystemId,
    at: Timestamp,
    data: &(impl HoleTypes + SystemClasses),
) -> Vec<SignatureKey> {
    let Some(connection) = state.connections.get(id).filter(|c| is_shown(state, c)) else {
        return Vec::new();
    };
    let Some(far) = connection.other_end(system) else {
        return Vec::new();
    };
    let claimed = with_merged_twin(state, *id)
        .into_iter()
        .filter_map(|id| state.connections.get(&id))
        .any(|c| {
            c.id.founding_signature()
                .is_some_and(|f| f.system_id == system)
                || c.wormhole_in(system).is_some_and(|w| w.sig_id.is_some())
        });
    if claimed {
        return Vec::new();
    }
    jump_candidates(state, system, far, at, data)
}

/// The claim suggestions for `system` at `at` (spec #100 §6.5), ordered by
/// connection ID: each shown connection end in `system` with no sig claimed
/// and at least one candidate (see [`end_candidates`]), with its
/// candidates. A hole the view shows as two entries is suggested once,
/// under its signature-keyed ID.
pub fn claim_suggestions(
    state: &MapState,
    system: SystemId,
    at: Timestamp,
    data: &(impl HoleTypes + SystemClasses),
) -> Vec<(ConnectionId, Vec<SignatureKey>)> {
    state
        .connections
        .values()
        .filter(|c| c.other_end(system).is_some())
        .filter(|c| is_listed(state, &c.id))
        .map(|c| (c.id, end_candidates(state, &c.id, system, at, data)))
        .filter(|(_, candidates)| !candidates.is_empty())
        .collect()
}
