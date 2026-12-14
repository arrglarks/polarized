//! The EVE-Scout import (spec #131 §2.3–§5, §11): which entries of a feed
//! copy a map takes, and what each one writes, as **imported connections**.
//!
//! [`plan_import`] decides, from the map's state and a copy's entries
//! alone, what to do with each entry ([`EntryAction`]); and
//! [`MapDocument::import_eve_scout`] writes that plan in one edit. Every
//! value written comes from the feed alone (the same keys, the same
//! values), so members importing the same copy concurrently merge with no
//! conflict and no duplicate connection.
//!
//! # What an entry writes (§4, §5.1)
//!
//! - the connection `low:high@<hub>/<hub sig>`, founded on the hub-side
//!   signature (ADR 0010), first seen at the entry's `created_at`, written
//!   only when the import creates it;
//! - both signatures claimed on its ends. A signature not yet on the map
//!   is added as a Cosmic Signature in group Wormhole, signal 100, with
//!   the entry's times; one already there keeps its fields, except that
//!   group Unknown becomes Wormhole;
//! - `wh_type` on the side `wh_exits_outward` names, K162 on the other;
//! - a system not yet on the map, added plainly with `added_at` = the
//!   entry's `created_at`;
//! - `/source` = `eve-scout/<id>` ([`source_of`]), on the connection only.
//!
//! Never mass, a collapsed report or an expiry.
//!
//! # Which entries it takes (§2.3–§2.5, §3)
//!
//! An entry is skipped ([`Skip`]) when it has expired; when a shown
//! connection without its `/source` already claims either of its
//! signatures (or is its connection); when its connection, its far system
//! or its hub is removed; and, to be added, unless it **touches** the map:
//! its hub or far system is reached from a home over open connections
//! (the walk cascade removal uses). Imports carry reach, so touch repeats
//! to a fixed point.

use std::fmt;

use crate::cascade::{is_shown, reached_from_homes};
use crate::{
    Connection, ConnectionId, HoleType, MapState, SigId, SignatureKey, SystemId, Timestamp,
    Wormhole,
};

/// What `/source` starts with on a connection EVE-Scout's feed brought in.
pub const EVE_SCOUT_SOURCE: &str = "eve-scout/";

/// An entry's `id`: EVE-Scout's ID for the hub-side signature. A JSON
/// string in the feed, compared as a number.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct EntryId(pub u64);

impl fmt::Display for EntryId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

/// One wormhole out of a hub, as a good copy of EVE-Scout's feed lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub id: EntryId,
    /// `out_system_id`: always the hub (Thera or Turnur today).
    pub hub: SystemId,
    /// `out_signature`: the signature in the hub.
    pub hub_sig: SigId,
    /// `in_system_id`: the system on the other side.
    pub far: SystemId,
    /// `in_signature`: the signature there.
    pub far_sig: SigId,
    /// The hole type that isn't K162 (the other side is K162).
    pub wh_type: HoleType,
    /// `wh_exits_outward`: `wh_type` is on the hub's side (`true`) or the
    /// far side (`false`).
    pub exits_outward: bool,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
    pub expires_at: Timestamp,
}

impl Entry {
    /// The connection this entry stands for: founded on the hub-side
    /// signature (ADR 0010), so scout edits never change it.
    pub fn connection_id(&self) -> ConnectionId {
        ConnectionId::founded(self.hub, self.far, self.hub_key())
            .expect("a checked entry joins two different systems")
    }

    /// The hub-side signature.
    pub fn hub_key(&self) -> SignatureKey {
        SignatureKey {
            system_id: self.hub,
            sig_id: self.hub_sig,
        }
    }

    /// The far-side signature.
    pub fn far_key(&self) -> SignatureKey {
        SignatureKey {
            system_id: self.far,
            sig_id: self.far_sig,
        }
    }

    /// The wormhole this entry says is on `system`'s side: its sig, and
    /// `wh_type` or K162 as `wh_exits_outward` says.
    pub fn wormhole_in(&self, system: SystemId) -> Wormhole {
        let k162 = || HoleType::parse("K162").expect("K162 is a hole type");
        let (sig, outward) = if system == self.hub {
            (self.hub_sig, self.exits_outward)
        } else {
            (self.far_sig, !self.exits_outward)
        };
        Wormhole {
            sig_id: Some(sig),
            hole_type: Some(if outward {
                self.wh_type.clone()
            } else {
                k162()
            }),
        }
    }
}

/// The `/source` an import of entry `id` writes: `eve-scout/<id>`.
pub fn source_of(id: EntryId) -> String {
    format!("{EVE_SCOUT_SOURCE}{id}")
}

/// The EVE-Scout entry an imported connection's `/source` names, if it
/// names one.
pub fn entry_of(connection: &Connection) -> Option<EntryId> {
    connection
        .source
        .as_deref()?
        .strip_prefix(EVE_SCOUT_SOURCE)?
        .parse()
        .ok()
        .map(EntryId)
}

/// Why the import leaves an entry alone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Skip {
    /// Its `expires_at` has passed (§2.2).
    Expired,
    /// A shown connection without this entry's `/source` already claims
    /// one of its signatures, or is its connection (§2.3).
    ClaimedElsewhere(ConnectionId),
    /// Its connection, far system or hub carries `removed_at` (§2.4). A
    /// removed hub blocks too, until a far-side touch can add it again
    /// (§8.3, #239).
    Removed,
    /// Neither its hub nor its far system is reached from a home (§2.5).
    NotTouching,
    /// It is already imported: nothing to write.
    Imported,
    /// The copy lists the same connection under a greater `id` too.
    Relisted,
}

/// What the import does with one entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EntryAction {
    /// Write it as a new imported connection (§4).
    Create(Entry),
    /// Leave the map alone for it.
    Skip(EntryId, Skip),
}

/// What importing a copy's entries into a map does: one action per entry,
/// in the copy's order.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ImportPlan {
    pub actions: Vec<EntryAction>,
}

impl ImportPlan {
    /// The connections it creates.
    pub fn created(&self) -> impl Iterator<Item = ConnectionId> + '_ {
        self.actions.iter().filter_map(|a| match a {
            EntryAction::Create(entry) => Some(entry.connection_id()),
            EntryAction::Skip(..) => None,
        })
    }
}

/// What importing `entries` into the map in `state` at `now` writes: each
/// entry's [`EntryAction`]. Touch repeats to a fixed point: an entry it
/// takes carries reach to its hub and far system, and so on.
pub fn plan_import(state: &MapState, entries: &[Entry], now: Timestamp) -> ImportPlan {
    let mut actions: Vec<Option<EntryAction>> = vec![None; entries.len()];
    // The map as it will be once the planned imports are written: reach
    // is walked on it.
    let mut planned = state.clone();
    loop {
        let reached = reached_from_homes(&planned);
        let mut grew = false;
        for (entry, action) in entries.iter().zip(&mut actions) {
            if action.is_some() {
                continue;
            }
            let relisted = entries
                .iter()
                .any(|e| e.id > entry.id && e.connection_id() == entry.connection_id());
            let decision = if relisted {
                Decision::Skip(Skip::Relisted)
            } else {
                decide(state, entry, now)
            };
            match decision {
                Decision::Skip(skip) => *action = Some(EntryAction::Skip(entry.id, skip)),
                Decision::Add => {
                    if reached.contains(&entry.hub) || reached.contains(&entry.far) {
                        add_planned(&mut planned, entry);
                        *action = Some(EntryAction::Create(entry.clone()));
                        grew = true;
                    }
                }
            }
        }
        if !grew {
            break;
        }
    }
    let actions = entries
        .iter()
        .zip(actions)
        .map(|(entry, action)| action.unwrap_or(EntryAction::Skip(entry.id, Skip::NotTouching)))
        .collect();
    ImportPlan { actions }
}

enum Decision {
    Skip(Skip),
    /// Add it, if it touches the map.
    Add,
}

/// What the map in `state` says about `entry`, before touch.
fn decide(state: &MapState, entry: &Entry, now: Timestamp) -> Decision {
    if entry.expires_at <= now {
        return Decision::Skip(Skip::Expired);
    }
    let id = entry.connection_id();
    let source = source_of(entry.id);
    let ours = |c: &Connection| c.source.as_deref() == Some(source.as_str());
    let keys = [entry.hub_key(), entry.far_key()];
    if let Some(other) = state.connections.values().find(|c| {
        is_shown(state, c)
            && !ours(c)
            && (c.id == id
                || keys.iter().any(|k| {
                    c.wormhole_in(k.system_id)
                        .is_some_and(|w| w.sig_id == Some(k.sig_id))
                }))
    }) {
        return Decision::Skip(Skip::ClaimedElsewhere(other.id));
    }
    let removed = |system: SystemId| {
        state
            .systems
            .get(&system)
            .is_some_and(|s| s.removed_at.is_some())
    };
    match state.connections.get(&id) {
        Some(c) if c.removed_at.is_some() => return Decision::Skip(Skip::Removed),
        Some(_) => return Decision::Skip(Skip::Imported),
        None => {}
    }
    if removed(entry.far) || removed(entry.hub) {
        return Decision::Skip(Skip::Removed);
    }
    Decision::Add
}

/// Adds `entry`'s connection and systems to `state`, as writing it would.
fn add_planned(state: &mut MapState, entry: &Entry) {
    for system in [entry.hub, entry.far] {
        state
            .systems
            .entry(system)
            .or_insert_with(|| crate::System::new(system, entry.created_at));
    }
    let id = entry.connection_id();
    let mut connection =
        Connection::new(entry.hub, entry.far, entry.created_at).expect("two different systems");
    connection.id = id;
    connection.low_wormhole = entry.wormhole_in(id.low());
    connection.high_wormhole = entry.wormhole_in(id.high());
    connection.source = Some(source_of(entry.id));
    state.connections.insert(id, connection);
}
