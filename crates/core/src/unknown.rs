//! Unknown systems: the far side of a wormhole signature no connection has
//! claimed yet. They are worked out on read and never stored (ADR 0009).

use crate::document::MapState;
use crate::signature::{Signature, SignatureGroup, SignatureKey};
use crate::system::SystemId;
use crate::time::Timestamp;
use crate::wormhole::{HoleTypes, SystemClasses, signature_expires_at};

/// Whether a connection's wormhole in `key`'s system claims `key`'s sig ID.
/// Collapsed and removed connections count: they keep claiming their
/// signatures (ADR 0009, ADR 0011). A connection founded on it (ADR 0010)
/// claims it the same way, until choosing "Unknown" clears its end (spec
/// #100 §8.2).
pub fn is_claimed(state: &MapState, key: &SignatureKey) -> bool {
    state.connections.values().any(|c| {
        c.wormhole_in(key.system_id)
            .is_some_and(|w| w.sig_id.as_ref() == Some(&key.sig_id))
    })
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
/// expired at `at` and whose hole type leads to `to`'s class, is a K162, or
/// is unknown.
pub fn jump_candidates(
    state: &MapState,
    from: SystemId,
    to: SystemId,
    at: Timestamp,
    data: &(impl HoleTypes + SystemClasses),
) -> Vec<SignatureKey> {
    let class = data.class_of(to);
    unknown_systems(state)
        .filter(|sig| sig.system_id == from && at < signature_expires_at(sig, data))
        .filter(|sig| match &sig.hole_type {
            None => true,
            Some(t) if t.is_k162() => true,
            Some(t) => match data.lookup(t).and_then(|info| info.target) {
                Some(target) => class == Some(target),
                None => true,
            },
        })
        .map(|sig| SignatureKey {
            system_id: sig.system_id,
            sig_id: sig.sig_id,
        })
        .collect()
}
