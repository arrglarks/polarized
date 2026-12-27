//! Unknown systems: the far side of a wormhole signature no connection has
//! claimed yet. They are worked out on read and never stored (ADR 0009).

use crate::cascade::is_shown;
use crate::connection::{Connection, ConnectionId};
use crate::document::MapState;
use crate::eve_scout::left_by_imports;
use crate::hole::{is_listed, listed_as, with_merged_twin};
use crate::signature::{Signature, SignatureGroup, SignatureKey};
use crate::system::SystemId;
use crate::time::Timestamp;
use crate::wormhole::{HoleTypes, SystemClasses, seen_class, seen_expires_at};

/// Whether a connection claims signature `key` ([`holds_claim`]): a wormhole
/// signature none does stands for an unknown system (ADR 0009). Collapsed
/// connections count, removed ones don't (ADR 0011).
pub fn is_claimed(state: &MapState, key: &SignatureKey) -> bool {
    state
        .connections
        .values()
        .any(|c| holds_claim(state, c, key))
}

/// Whether connection `c`'s wormhole in `key`'s system claims `key`.
///
/// Only a connection that is shown does (ADR 0011, #611): while it is
/// hidden, its claim lapses, so the signature can stand for an unknown
/// system that "Leads to" names or a jump resolves. Nothing is written for
/// this, so undo or a merge that shows the connection again finds its claim
/// as it was. Another connection may have claimed the signature meanwhile;
/// then the two are a conflicting claim ([`is_conflicting`]).
///
/// The exception is a signature removed EVE-Scout imports left behind, still
/// as the import wrote it ([`left_by_imports`], and no size set by hand):
/// they keep claiming it, so turning the import off doesn't fill the hub
/// with unknown systems.
pub fn holds_claim(state: &MapState, c: &Connection, key: &SignatureKey) -> bool {
    stores_claim(state, c, key)
        && (is_shown(state, c)
            || (state.signatures.get(key))
                .is_some_and(|sig| sig.size.is_none() && left_by_imports(state, sig)))
}

/// Whether the map has `key` stored as claimed by connection `c`, shown or
/// not: what `c` claims, or would claim once it is shown again.
///
/// A signature added after `c` was hidden is a new sighting that the hidden
/// hole doesn't stand for, so it doesn't count: a cascade removal deleted
/// it, say, and it was pasted again.
pub(crate) fn stores_claim(state: &MapState, c: &Connection, key: &SignatureKey) -> bool {
    let stored = c
        .wormhole_in(key.system_id)
        .is_some_and(|w| w.sig_id == Some(key.sig_id));
    let new_sighting = || {
        let added_at = state.signatures.get(key).map(|sig| sig.created_at);
        hidden_at(state, c).is_some_and(|at| added_at.is_some_and(|added| added > at))
    };
    stored && !new_sighting()
}

/// When connection `c` was hidden: the earliest mark that hides it, its own
/// or an end's. `None` for a shown one.
pub(crate) fn hidden_at(state: &MapState, c: &Connection) -> Option<Timestamp> {
    let system_mark = |id: SystemId| state.systems.get(&id).and_then(|s| s.removed_at);
    [
        c.removed_at,
        system_mark(c.id.low()),
        system_mark(c.id.high()),
    ]
    .into_iter()
    .flatten()
    .min()
}

/// The connections on the map that claim signature `key` through their
/// wormhole in its system (spec #100 §9.2), ordered by ID: shown ones only,
/// collapsed included. A hole the view shows as two entries (ADR 0010)
/// counts once, by its signature-keyed ID. Two or more is a conflicting
/// claim.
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
