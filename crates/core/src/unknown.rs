//! Unknown systems: the far side of a wormhole signature no connection has
//! claimed yet. They are worked out on read and never stored (ADR 0009).

use crate::document::MapState;
use crate::signature::{Signature, SignatureGroup, SignatureKey};

/// Whether a connection's wormhole in `key`'s system claims `key`'s sig ID,
/// or a connection was founded on it (ADR 0010). Collapsed and removed
/// connections count: they keep claiming their signatures (ADR 0009,
/// ADR 0011).
pub fn is_claimed(state: &MapState, key: &SignatureKey) -> bool {
    state.connections.values().any(|c| {
        c.id.founding_signature() == Some(key)
            || c.wormhole_in(key.system_id)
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
