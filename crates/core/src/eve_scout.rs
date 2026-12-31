//! The EVE-Scout import (spec #131 §2.3–§5, §11): which entries of a feed
//! copy a map takes, and what each one writes, as **imported connections**.
//!
//! [`plan_import`] decides, from the map's state, a copy's entries and who is
//! online, what to do with each entry ([`EntryAction`]); and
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
//! # A scout's EOL (§5.2–§5.5)
//!
//! A scout reported EOL when the entry's `expires_at` is more than 10
//! minutes earlier than its natural one ([`Entry::scout_eol`]). The import
//! then writes an EOL 4h report by [`eve_scout_actor`] on the connection,
//! dated `expires_at` − 4 h, when it is newer than the connection's
//! report. `/source_eol_at` keeps the last scout EOL applied, and only a
//! newer one is applied, so a member's Undo EOL holds until a scout
//! reports EOL again.
//!
//! # Which entries it takes (§2.3–§2.5, §3)
//!
//! An entry is skipped ([`Skip`]) when it has expired; when a connection on the
//! map without its `/source` already claims either of its signatures (or is its
//! connection); when its own connection is removed and §8 doesn't bring it
//! back; and, to be added, unless it **touches** the map: its hub or far system
//! is in a chain with an anchor ([`anchored`]), over connections in any state.
//! The lone card of a character in J-space counts too, so a character in Thera
//! brings in Thera's holes. Imports join chains, so touch repeats to a fixed
//! point.
//!
//! That is the one write that who is online decides (D39 of #745). Members who
//! know of different characters write each entry identically, so they end up
//! with both sets. Following and retiring go by the map, the feed and the
//! clock alone, so no import is removed because its chain hides.
//!
//! A removed hub or far system doesn't block an entry (#658, which replaces
//! the spec's rule for the far system): retiring an import takes its far
//! system too, and that says nothing about the next hole leading there.
//! Neither joins a chain, though, so it makes an entry touch only if it shows
//! by itself: as a home, or for a character in J-space.
//!
//! # Retirement (§7)
//!
//! [`plan_retirement`] picks the imports whose entry has left the feed: by
//! the map's own clock (Expired), or by absence from a copy generated after
//! the newest one this installation saw listing it ([`Listings`]);
//! [`MapDocument::retire_eve_scout`] writes ADR 0011's removal for each,
//! with `/source_dismissed_at`. The import never clears that connection's
//! `removed_at` for the same `id`, so a stale copy can't bring a retired
//! import back. In the same edit, the signatures it leaves in systems still
//! on the map go if only removed imports claim them and no member edited or
//! pasted over them (#288), as those of a removed system go when it is
//! added again (§8.4); a re-listing writes the hub signature again.
//!
//! [`MapDocument::retire_eve_scout`]: crate::MapDocument::retire_eve_scout
//!
//! # The switch (§9)
//!
//! Each map has a shared switch, [`ImportSwitch`], read with
//! [`import_on`]: absent means on. While it's off, [`plan_import`] skips
//! every entry ([`Skip::Off`]), and every live import is retired
//! ([`plan_switch_off`], [`Retire::Off`]) at the switch's change time, with
//! `/source_off_at` instead of a dismissal: whenever a member sees it off,
//! so a lagging member's late adds go too. On again, an import carrying
//! `/source_off_at` that a copy still lists is restored
//! ([`EntryAction::Restore`]).
//!
//! # Following scouts' edits (§6)
//!
//! An import leaves markers ([`crate::SourceMarkers`]): the entry's
//! `updated_at` and each followed field's feed value as last applied. A
//! newer entry rewrites only the fields whose feed value changed
//! ([`EntryAction::Follow`]), so a member's edit to any other field stands;
//! a moved far system re-points the hub signature ([`EntryAction::Repoint`]).
//! A collapsed import is frozen ([`Skip::Collapsed`]). A member's re-point,
//! or adding a removed import again, leaves a connection with no `/source`,
//! and the entry is skipped from then on.
//!
//! # Bringing imports back (§8)
//!
//! A removed import is added again, as ADR 0011's new hole
//! ([`EntryAction::Create`]), when its entry touches and either re-lists it
//! under a greater `id`, or the removal took it only as collateral (its
//! `/source_dismissed_at` isn't its `removed_at`): a member's direct
//! removal and a retirement stand. An import on the map adopts a re-listing
//! under a greater `id` ([`EntryAction::Adopt`]); a smaller `id` changes
//! nothing ([`Skip::Relisted`]). An import's removed ends are added again with
//! it, whatever removed them, and their stale signatures go in the same edit
//! ([`ImportPlan::stale_signatures`]).
//!
//! An import with no mark of its own can still be off the map, by a removed
//! end: another member's late retirement of an older import, say, merged after
//! this one was added (#660). When its entry touches, its removed ends are
//! added again, whatever removed them: whoever did so didn't have this import
//! on view. It isn't a new hole, so everything else on it stays, and the entry
//! is followed as on any import on the map ([`EntryAction::ShowAgain`]).

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::time::Duration;

use crate::cascade::is_on_map;
use crate::chains::anchored;
use crate::hole::{merged_connection, merged_twin};
use crate::signature::{ScanGroup, Signature, SignatureGroup};
use crate::unknown::stores_claim;
use crate::wormhole::EOL_4H_LIFETIME;
use crate::wormhole::{HoleTypes, LifeStatus, seen_estimate};
use crate::{
    ActorId, Connection, ConnectionId, EolStage, HoleType, MapState, Report, SigId, SignatureKey,
    SourceMarkers, SystemId, Timestamp, Wormhole,
};

/// What `/source` starts with on a connection EVE-Scout's feed brought in.
pub const EVE_SCOUT_SOURCE: &str = "eve-scout/";

/// Who an EOL report the import writes is by: a fixed, well-known actor,
/// so every member writes the identical report (spec #131 §5.3). It only
/// ever appears inside reports, never as an Automerge actor.
pub fn eve_scout_actor() -> ActorId {
    ActorId(b"eve-scout".to_vec())
}

/// How much earlier than a hole's natural `expires_at` the feed's must be
/// before a scout is taken to have reported it EOL (spec #131 §5.2).
const SCOUT_EOL_MARGIN: Duration = Duration::from_secs(10 * 60);

/// EVE-Scout's margin: its `expires_at` is this long after the hole's
/// natural end (spec #131 §5.1).
const FEED_EXPIRY_MARGIN: Duration = Duration::from_secs(60 * 60);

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
    /// `wh_type`'s lifetime in the static data: how [`Entry::scout_eol`]
    /// tells a scout's EOL from the hole's natural expiry.
    pub lifetime: Duration,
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

    /// When a scout reported this hole EOL, as the time of the EOL 4h
    /// report the import writes for it (spec #131 §5.2): `expires_at` − 4 h,
    /// so the report expires exactly at `expires_at`. A scout reported EOL
    /// when `expires_at` is more than 10 minutes earlier than `created_at`
    /// + `wh_type`'s lifetime + 1 h. EOL 1h is never inferred.
    pub fn scout_eol(&self) -> Option<Timestamp> {
        let natural = millis(self.lifetime + FEED_EXPIRY_MARGIN - SCOUT_EOL_MARGIN);
        (self.expires_at.0 < self.created_at.0.saturating_add(natural))
            .then(|| Timestamp(self.expires_at.0 - millis(EOL_4H_LIFETIME)))
    }

    /// The EOL 4h report by EVE-Scout for this entry's scout EOL, if any.
    pub fn scout_eol_report(&self) -> Option<Report<EolStage>> {
        self.scout_eol().map(|at| Report {
            value: EolStage::Eol4h,
            at,
            by: eve_scout_actor(),
        })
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

/// The map's EVE-Scout import switch (spec #131 §9.1): `eve_scout_import`
/// and `eve_scout_import_changed_at` at the document's root. Absent means
/// on, with no change time. Any member can flip it for everyone;
/// concurrent flips are last-write-wins.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ImportSwitch {
    pub on: bool,
    /// When a member last flipped it, if ever.
    pub changed_at: Option<Timestamp>,
}

impl Default for ImportSwitch {
    fn default() -> Self {
        Self {
            on: true,
            changed_at: None,
        }
    }
}

/// Whether the map in `state` takes EVE-Scout's feed (spec #131 §9). While
/// it doesn't, nothing is added, updated or added again: whatever writes
/// imports checks this first.
pub fn import_on(state: &MapState) -> bool {
    state.eve_scout_import.on
}

/// Why the import leaves an entry alone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Skip {
    /// Its `expires_at` has passed (§2.2).
    Expired,
    /// A connection on the map without this entry's `/source` already claims
    /// one of its signatures, or is its connection (§2.3).
    ClaimedElsewhere(ConnectionId),
    /// Its connection is off the map (§2.4), and §8 doesn't bring it
    /// back:
    ///
    /// - a member removed it directly or it was retired
    ///   (`/source_dismissed_at` is its `removed_at`), and the copy lists it
    ///   under the `id` it already had;
    /// - it was removed as a member's own connection, with no `/source`; or
    /// - the import of its hub signature is off the map under another far
    ///   system.
    ///
    /// Otherwise a removed hub or far system doesn't block the entry (§8.3,
    /// #658, #660).
    Removed,
    /// Neither its hub nor its far system is in a chain with an anchor (D38 of
    /// #745, which replaces §2.5).
    NotTouching,
    /// It is already imported, and the copy carries no scout edit newer
    /// than the one last applied: nothing to write.
    Imported,
    /// Its imported connection is collapsed: frozen, so the feed writes
    /// nothing onto it until the collapse is undone (§6.4).
    Collapsed,
    /// The copy, or the map's `/source`, holds the same connection under a
    /// greater `id` (§8.1).
    Relisted,
    /// The map has the import switched off (§9.2).
    Off,
}

/// What the import does with one entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EntryAction {
    /// Write it as a new imported connection (§4), with an EOL 4h report
    /// if a scout reported it EOL (§5.2). A removed import of it is added
    /// again this way, as ADR 0011's new hole (§8.1, §8.2): first seen at
    /// its `created_at`, reports cleared, markers reset, its removed ends
    /// added again.
    Create(Entry),
    /// It re-lists its imported connection on the map under a greater `id`
    /// (§8.1): rewrite `/source`, and follow the fields [`Changes`] names.
    Adopt(Entry, Changes),
    /// Follow a scout's edit on its imported connection (§6.1, §6.2):
    /// rewrite the fields [`Changes`] names, and the markers.
    Follow(Entry, Changes),
    /// A scout moved its far system (§6.3): re-point the founding signature
    /// of imported connection `from` onto a new hole at the entry's far
    /// system, then write the entry there.
    Repoint { entry: Entry, from: ConnectionId },
    /// A scout reported its imported connection EOL more recently than the
    /// import last applied (§5.5): record that in `/source_eol_at`, and
    /// write the EOL 4h report by EVE-Scout if `report`, that is, if it is
    /// newer than the connection's current one (§5.4, ADR 0012).
    ScoutEol { entry: Entry, report: bool },
    /// Turning the import on again restores its imported connection, which
    /// the switch retired (§9.3): clear `removed_at` and `/source_off_at`,
    /// add its ends the switch removed again, and claim its hub signature
    /// again if it gave that up meanwhile (#597).
    Restore(Entry),
    /// Only a removed end keeps its imported connection off the map, which has
    /// no mark of its own (#660): add its removed ends again, whatever removed
    /// them, claim its hub signature again if it gave that up meanwhile (#597),
    /// and add the entry's signatures it claims again if a member deleted them.
    /// Then do what the entry would on an import on the map, if anything:
    /// [`EntryAction::Follow`], [`EntryAction::Adopt`] or
    /// [`EntryAction::ScoutEol`].
    ShowAgain(Entry, Option<Box<EntryAction>>),
    /// Leave the map alone for it.
    Skip(EntryId, Skip),
}

/// Which fields a scout changed since the import last applied the entry
/// (§6.1): each is rewritten from the feed; the others, which a member may
/// have edited, are left alone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Changes {
    /// The far signature: the far side's sig and its signature record.
    pub far_sig: bool,
    /// `wh_type` or its direction: both sides' hole types.
    pub holes: bool,
    /// A scout EOL newer than the one last applied (§5.5), as
    /// [`EntryAction::ScoutEol`] applies it: `Some(true)` also writes the
    /// report.
    pub scout_eol: Option<bool>,
}

/// What importing a copy's entries into a map does: one action per entry,
/// in the copy's order, and the stale signatures of the systems it adds
/// again.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ImportPlan {
    pub actions: Vec<EntryAction>,
    /// The signatures of each removed system, hub or far, that creating,
    /// re-pointing or showing an import again adds again, that only removed
    /// imported connections claim, that the plan doesn't claim again and
    /// that are still as an import wrote them: deleted in the same edit
    /// (§8.4, #658, #660). Signatures members pasted or edited, or that
    /// anything else claims, stay.
    pub stale_signatures: BTreeSet<SignatureKey>,
}

impl ImportPlan {
    /// The connections it creates.
    pub fn created(&self) -> impl Iterator<Item = ConnectionId> + '_ {
        self.actions.iter().filter_map(|a| match a {
            EntryAction::Create(entry) => Some(entry.connection_id()),
            _ => None,
        })
    }
}

/// What importing `entries` into the map in `state` at `now` writes: each
/// entry's [`EntryAction`]. `online` are the systems with an online character
/// whose location isn't hidden from the map. Touch repeats to a fixed point: an
/// entry it takes joins its hub and far system to the chain, and so on.
pub fn plan_import(
    state: &MapState,
    entries: &[Entry],
    online: &BTreeSet<SystemId>,
    now: Timestamp,
) -> ImportPlan {
    if !import_on(state) {
        let actions = entries
            .iter()
            .map(|entry| EntryAction::Skip(entry.id, Skip::Off))
            .collect();
        // Nothing is added again, so nothing is cleaned either (§8.4).
        return ImportPlan {
            actions,
            stale_signatures: BTreeSet::new(),
        };
    }
    let mut actions: Vec<Option<EntryAction>> = vec![None; entries.len()];
    // The map as it will be once the planned imports are written: whether an
    // entry touches is judged on it.
    let mut planned = state.clone();
    loop {
        let anchored = anchored(&planned, online);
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
            let touches = || anchored.contains(&entry.hub) || anchored.contains(&entry.far);
            match decision {
                Decision::Skip(skip) => *action = Some(EntryAction::Skip(entry.id, skip)),
                Decision::Update(update) => *action = Some(update),
                Decision::Repoint(from) => {
                    planned.connections.remove(&from);
                    add_planned(&mut planned, entry);
                    *action = Some(EntryAction::Repoint {
                        entry: entry.clone(),
                        from,
                    });
                    grew = true;
                }
                Decision::Restore(id) => {
                    // As writing it does: only an end the switch removed
                    // comes back, so one that stays removed joins no chain.
                    let off_at = planned.connections.get_mut(&id).and_then(|c| {
                        c.removed_at = None;
                        c.source_off_at
                    });
                    for system in [entry.hub, entry.far] {
                        if let Some(s) = planned.systems.get_mut(&system)
                            && s.removed_at.is_some()
                            && s.removed_at == off_at
                        {
                            s.removed_at = None;
                        }
                    }
                    *action = Some(EntryAction::Restore(entry.clone()));
                    grew = true;
                }
                Decision::Add => {
                    if touches() {
                        add_planned(&mut planned, entry);
                        *action = Some(EntryAction::Create(entry.clone()));
                        grew = true;
                    }
                }
                Decision::ShowAgain(update) => {
                    if touches() {
                        add_planned_ends(&mut planned, entry);
                        let update = update.map(Box::new);
                        *action = Some(EntryAction::ShowAgain(entry.clone(), update));
                        grew = true;
                    }
                }
            }
        }
        if !grew {
            break;
        }
    }
    let actions: Vec<EntryAction> = entries
        .iter()
        .zip(actions)
        .map(|(entry, action)| action.unwrap_or(EntryAction::Skip(entry.id, Skip::NotTouching)))
        .collect();
    let stale_signatures = stale_in_added_again(state, &actions);
    ImportPlan {
        actions,
        stale_signatures,
    }
}

/// The signatures of the removed systems `actions` add again that are stale
/// (§8.4, #658): see [`ImportPlan::stale_signatures`].
fn stale_in_added_again(state: &MapState, actions: &[EntryAction]) -> BTreeSet<SignatureKey> {
    let removed = |system: &SystemId| {
        state
            .systems
            .get(system)
            .is_some_and(|s| s.removed_at.is_some())
    };
    let mut added_again: BTreeSet<SystemId> = BTreeSet::new();
    let mut claimed_again: BTreeSet<SignatureKey> = BTreeSet::new();
    for action in actions {
        let entry = match action {
            EntryAction::Create(entry)
            | EntryAction::Repoint { entry, .. }
            | EntryAction::ShowAgain(entry, _) => {
                added_again.extend([entry.hub, entry.far].iter().filter(|s| removed(s)));
                entry
            }
            // It claims its signatures again, but its ends aren't cleaned.
            EntryAction::Restore(entry) => entry,
            _ => continue,
        };
        claimed_again.extend([entry.hub_key(), entry.far_key()]);
    }
    state
        .signatures
        .values()
        .filter(|sig| added_again.contains(&sig.system_id) && !claimed_again.contains(&sig.key()))
        .filter(|sig| left_by_imports(state, sig))
        .map(Signature::key)
        .collect()
}

/// The signatures in systems still on the map that retiring `retired` left
/// behind (§7, #288): each that one of them claimed, and that
/// [`left_by_imports`]. `state` is the map after the retirement. A
/// signature in a system the retirement removed goes with its system.
pub(crate) fn signatures_left_by_retirement(
    state: &MapState,
    retired: &BTreeSet<ConnectionId>,
) -> BTreeSet<SignatureKey> {
    let on_map = |system: &SystemId| {
        state
            .systems
            .get(system)
            .is_some_and(|s| s.removed_at.is_none())
    };
    retired
        .iter()
        .filter_map(|id| state.connections.get(id))
        .flat_map(|c| [c.id.low(), c.id.high()].map(|end| (end, c.wormhole_in(end))))
        .filter(|(end, _)| on_map(end))
        .filter_map(|(end, wormhole)| {
            Some(SignatureKey {
                system_id: end,
                sig_id: wormhole?.sig_id?,
            })
        })
        .filter(|key| {
            state
                .signatures
                .get(key)
                .is_some_and(|sig| left_by_imports(state, sig))
        })
        .collect()
}

/// Whether `sig` is a stale import's signature: still as the import wrote
/// it ([`as_imported`]), and with only removed imported connections (at
/// least one) stored as claiming it.
pub(crate) fn left_by_imports(state: &MapState, sig: &Signature) -> bool {
    let key = sig.key();
    let mut claimants = state
        .connections
        .values()
        .filter(|c| stores_claim(state, c, &key))
        .peekable();
    as_imported(sig)
        && claimants.peek().is_some()
        && claimants.all(|c| c.removed_at.is_some() && entry_of(c).is_some())
}

/// Whether `sig` is still as the import writes a new signature (§4.3): no
/// member pasted over it or edited it.
fn as_imported(sig: &Signature) -> bool {
    sig.scan_group == ScanGroup::CosmicSignature
        && sig.group == SignatureGroup::Wormhole
        && sig.name.is_none()
        && sig.signal_strength >= 100.0
        && sig.hole_type.is_none()
        && sig.class.is_none()
        && sig.size.is_none()
        && sig.eol.is_none()
        && sig.mass.is_none()
}

enum Decision {
    Skip(Skip),
    /// Write what [`feed_update`] says on its imported connection on the map.
    Update(EntryAction),
    /// Add it, if it touches the map.
    Add,
    Repoint(ConnectionId),
    /// Restore its switch-retired imported connection.
    Restore(ConnectionId),
    /// Add the removed ends that keep its imported connection off the map
    /// again, if it touches the map, and write what [`feed_update`] says on it.
    ShowAgain(Option<EntryAction>),
}

/// What the map in `state` says about `entry`, before touch.
fn decide(state: &MapState, entry: &Entry, now: Timestamp) -> Decision {
    if entry.expires_at <= now {
        return Decision::Skip(Skip::Expired);
    }
    let id = entry.connection_id();
    // An import of the hole this entry stands for: founded on its hub
    // signature, under this entry's `id` or another listing's (§8.1).
    // Where the far system leads may have moved since.
    let hub_key = entry.hub_key();
    let listing =
        |c: &Connection| entry_of(c).filter(|_| c.id.founding_signature() == Some(&hub_key));
    let keys = [entry.hub_key(), entry.far_key()];
    if let Some(other) = state.connections.values().find(|c| {
        is_on_map(state, c)
            && listing(c).is_none()
            && (c.id == id
                || keys.iter().any(|k| {
                    c.wormhole_in(k.system_id)
                        .is_some_and(|w| w.sig_id == Some(k.sig_id))
                }))
    }) {
        return Decision::Skip(Skip::ClaimedElsewhere(other.id));
    }
    if let Some((current, listed)) = state
        .connections
        .values()
        .filter(|c| is_on_map(state, c))
        .find_map(|c| Some((c, listing(c)?)))
    {
        if let Some(skip) = kept_as_is(current, listed, entry) {
            return Decision::Skip(skip);
        }
        if moved(current, entry) {
            return Decision::Repoint(current.id);
        }
        return match feed_update(current, listed, entry) {
            Some(update) => Decision::Update(update),
            None => Decision::Skip(Skip::Imported),
        };
    }
    // Switch-retired under this very `id` (§9.3): restored, not added
    // again as a new hole.
    if let Some(off) = state.connections.values().find(|c| {
        listing(c) == Some(entry.id) && c.removed_at.is_some() && c.source_off_at.is_some()
    }) {
        return Decision::Restore(off.id);
    }
    if let Some((off_map, listed)) = state
        .connections
        .get(&id)
        .and_then(|c| Some((c, listing(c)?)))
    {
        return match off_map.removed_at {
            Some(mark) => bring_back(off_map, mark, listed, entry),
            // Only a removed end keeps it off. It leads to the entry's far
            // system, so there is no re-point to follow.
            None => match kept_as_is(off_map, listed, entry) {
                Some(skip) => Decision::Skip(skip),
                None => Decision::ShowAgain(feed_update(off_map, listed, entry)),
            },
        };
    }
    if state.connections.values().any(|c| listing(c).is_some()) {
        // Off the map under another pair: a removal, or a removed end, stands
        // (§2.4, §6.3).
        return Decision::Skip(Skip::Removed);
    }
    match state.connections.get(&id) {
        Some(c) if c.removed_at.is_some() => return Decision::Skip(Skip::Removed),
        Some(_) => return Decision::Skip(Skip::Imported),
        None => {}
    }
    // A removed hub or far system doesn't block: both are added again.
    Decision::Add
}

/// Whether `entry` adds `removed`, its import listed under `listed` and
/// removed at `mark`, again (§8.1, §8.2), if it touches: when `entry`
/// re-lists it under a greater `id`, or when the removal took it only as
/// collateral (its `/source_dismissed_at` isn't its `removed_at`). Its
/// removed ends are added again with it, whatever removed them.
fn bring_back(removed: &Connection, mark: Timestamp, listed: EntryId, entry: &Entry) -> Decision {
    if listed > entry.id {
        return Decision::Skip(Skip::Relisted);
    }
    let collateral = removed.source_dismissed_at != Some(mark);
    if listed < entry.id || collateral {
        Decision::Add
    } else {
        Decision::Skip(Skip::Removed)
    }
}

/// Why `entry` leaves `current`, its import listed under `listed` with no
/// mark of its own, as it is, if it does: `current` is listed under a
/// greater `id` (§8.1), or collapsed, which freezes it: no follow-up, EOL
/// report, re-point or adoption (§6.4).
fn kept_as_is(current: &Connection, listed: EntryId, entry: &Entry) -> Option<Skip> {
    if listed > entry.id {
        Some(Skip::Relisted)
    } else if current.is_collapsed() {
        Some(Skip::Collapsed)
    } else {
        None
    }
}

/// Whether `entry` is newer than the one last applied to `current` (§6.1).
fn is_newer(current: &Connection, entry: &Entry) -> bool {
    (current.markers.updated_at).is_none_or(|at| entry.updated_at > at)
}

/// Whether a scout moved `entry`'s far system since it was last applied to
/// `current`, its import (§6.3).
fn moved(current: &Connection, entry: &Entry) -> bool {
    is_newer(current, entry)
        && current.markers.in_system != Some(entry.far)
        && current.other_end(entry.hub) != Some(entry.far)
}

/// What `entry` writes on `current`, its open import listed under `listed`,
/// which leads to its far system (§6.1, §6.2, §8.1): the fields whose feed
/// value changed, if it is newer than the one last applied, and a newer
/// scout EOL. A re-listing under a greater `id` is adopted along with them.
/// `None` if there is nothing to write.
fn feed_update(current: &Connection, listed: EntryId, entry: &Entry) -> Option<EntryAction> {
    let last = &current.markers;
    let followed = is_newer(current, entry).then(|| Changes {
        far_sig: last.in_sig != Some(entry.far_sig),
        holes: last.wh_type.as_ref() != Some(&entry.wh_type)
            || last.exits_outward != Some(entry.exits_outward),
        scout_eol: None,
    });
    let scout_eol = scout_eol(current, entry);
    // A scout's EOL bumps `updated_at` too: both are applied.
    let changes = Changes {
        scout_eol,
        ..followed.unwrap_or_default()
    };
    if listed < entry.id {
        return Some(EntryAction::Adopt(entry.clone(), changes));
    }
    if followed.is_some() {
        return Some(EntryAction::Follow(entry.clone(), changes));
    }
    scout_eol.map(|report| EntryAction::ScoutEol {
        entry: entry.clone(),
        report,
    })
}

/// What `entry`'s scout EOL does on `connection`, already imported from it
/// (§5.4, §5.5): nothing (`None`) unless it is newer than the one last
/// applied; then whether it also writes a report, which it does if it is
/// newer than the connection's.
fn scout_eol(connection: &Connection, entry: &Entry) -> Option<bool> {
    let report = entry.scout_eol_report()?;
    if connection.source_eol_at.is_some_and(|at| at >= report.at) {
        return None;
    }
    let newer = connection
        .eol
        .as_ref()
        .is_none_or(|current| report.cmp_latest(current).is_gt());
    Some(newer)
}

fn millis(duration: Duration) -> i64 {
    i64::try_from(duration.as_millis()).unwrap_or(i64::MAX)
}

/// Adds `entry`'s systems to `state`, as writing it would: a removed one
/// comes back.
fn add_planned_ends(state: &mut MapState, entry: &Entry) {
    for system in [entry.hub, entry.far] {
        state
            .systems
            .entry(system)
            .or_insert_with(|| crate::System::new(system, entry.created_at))
            .removed_at = None;
    }
}

/// Adds `entry`'s connection and systems to `state`, as writing it would:
/// a removed one comes back.
fn add_planned(state: &mut MapState, entry: &Entry) {
    add_planned_ends(state, entry);
    let id = entry.connection_id();
    let mut connection =
        Connection::new(entry.hub, entry.far, entry.created_at).expect("two different systems");
    connection.id = id;
    connection.low_wormhole = entry.wormhole_in(id.low());
    connection.high_wormhole = entry.wormhole_in(id.high());
    connection.source = Some(source_of(entry.id));
    connection.markers = markers_of(entry);
    state.connections.insert(id, connection);
}

/// How long [`Listings`] remembers a connection after the newest copy that
/// listed it: the longest wormhole lifetime plus the feed's 1 h margin. No
/// entry is listed longer than that.
const LISTINGS_KEPT: i64 = 49 * HOUR;

const HOUR: i64 = 3_600_000;

/// For each imported connection, the newest copy of the feed this
/// installation has seen listing it, by generation time (spec #131 §7.2).
/// Local to the installation and never stored in a map: retirement by
/// absence compares a copy against it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Listings {
    newest: BTreeMap<ConnectionId, Timestamp>,
    /// The same, by the entry `id` a copy listed: an imported connection
    /// whose entry a copy lists but skips (a scout's typo, an unknown
    /// system) still counts as listed through its `/source`.
    by_entry: BTreeMap<EntryId, Timestamp>,
}

/// What one entry a copy lists identifies, whether or not it passed the
/// checks (spec #131 §7.2): an entry skipped as malformed or expired is
/// still listed, so absence doesn't retire its import (an expired one is
/// left to the clock).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Listed {
    /// Its `id`, if that parses.
    pub id: Option<EntryId>,
    /// Its connection, if its two systems and hub signature parse.
    pub connection: Option<ConnectionId>,
}

impl From<&Entry> for Listed {
    fn from(entry: &Entry) -> Self {
        Self {
            id: Some(entry.id),
            connection: Some(entry.connection_id()),
        }
    }
}

impl Listings {
    /// Notes a good copy generated at `generated_at` listing `entries`.
    /// Copies can arrive out of order: an older one changes nothing for an
    /// entry a newer one listed. Forgets connections no copy has listed for
    /// [`LISTINGS_KEPT`].
    pub fn record<L: Into<Listed>>(
        &mut self,
        generated_at: Timestamp,
        listed: impl IntoIterator<Item = L>,
    ) {
        fn note<K: Ord>(map: &mut BTreeMap<K, Timestamp>, key: K, at: Timestamp) {
            map.entry(key)
                .and_modify(|newest| *newest = (*newest).max(at))
                .or_insert(at);
        }
        for listed in listed {
            let listed = listed.into();
            if let Some(connection) = listed.connection {
                note(&mut self.newest, connection, generated_at);
            }
            if let Some(id) = listed.id {
                note(&mut self.by_entry, id, generated_at);
            }
        }
        let newest = (self.newest.values().chain(self.by_entry.values()))
            .copied()
            .max()
            .unwrap_or(generated_at);
        let kept = |at: &mut Timestamp| at.0 > newest.0.max(generated_at.0) - LISTINGS_KEPT;
        self.newest.retain(|_, at| kept(at));
        self.by_entry.retain(|_, at| kept(at));
    }

    /// The generation time of the newest copy seen listing `connection`
    /// (under any entry `id`), or listing `entry` (whatever it identified
    /// as its connection), if any.
    pub fn newest(&self, connection: &ConnectionId, entry: Option<EntryId>) -> Option<Timestamp> {
        let by_entry = entry.and_then(|id| self.by_entry.get(&id));
        self.newest.get(connection).max(by_entry).copied()
    }

    /// Whether a copy generated at `generated_at` that this installation
    /// has noted ([`Listings::record`]) leaves `connection` (imported from
    /// `entry`) out, first seen at `first_seen`: it was generated after the
    /// newest copy listing it, or, with none seen, at least 1 h after
    /// `first_seen`.
    pub fn misses(
        &self,
        connection: &ConnectionId,
        entry: Option<EntryId>,
        first_seen: Timestamp,
        generated_at: Timestamp,
    ) -> bool {
        match self.newest(connection, entry) {
            Some(listed) => generated_at > listed,
            None => generated_at.0 >= first_seen.0 + HOUR,
        }
    }
}

/// Why an imported connection is retired (spec #131 §7.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Retire {
    /// The map's own lifetime model judges it Expired: retired at its
    /// expiry instant, the same for every member.
    Expired,
    /// A copy generated after the newest one listing it leaves it out:
    /// retired at that copy's generation time.
    Absent,
    /// The map has the import switched off: retired at the switch's change
    /// time, with `/source_off_at` (§9.2).
    Off,
}

/// One imported connection to retire, and when it left the feed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Retirement {
    pub connection: ConnectionId,
    /// Its `removed_at` (and `/source_dismissed_at`).
    pub at: Timestamp,
    pub why: Retire,
}

/// Which imported connections in `state` to retire at `now` (spec #131
/// §7.2), earliest first: every one on the map its lifetime model judges
/// Expired (collapsed ones have no estimate), and, with `copy` (a good
/// copy's generation time and this installation's [`Listings`], which
/// have noted it), every one on the map that copy leaves out. When both apply,
/// the clock's instant wins, as every member works out the same one.
pub fn plan_retirement(
    state: &MapState,
    hole_types: &impl HoleTypes,
    now: Timestamp,
    copy: Option<(Timestamp, &Listings)>,
) -> Vec<Retirement> {
    if !import_on(state) {
        return plan_switch_off(state, now);
    }
    let mut retirements: Vec<Retirement> = state
        .connections
        .values()
        .filter(|c| entry_of(c).is_some() && is_on_map(state, c))
        .filter_map(|c| {
            // The hole it is recorded for: with a member's jump-mapped
            // twin, its reports count too.
            let merged = merged_twin(state, &c.id)
                .and_then(|twin| state.connections.get(&twin))
                .map(|twin| merged_connection(c, twin));
            let expired = seen_estimate(merged.as_ref().unwrap_or(c), hole_types, now)
                .filter(|e| e.status == LifeStatus::Expired)
                .map(|e| Retirement {
                    connection: c.id,
                    at: e.expires_at,
                    why: Retire::Expired,
                });
            expired.or_else(|| {
                let (generated_at, listings) = copy?;
                listings
                    .misses(&c.id, entry_of(c), c.first_seen, generated_at)
                    .then_some(Retirement {
                        connection: c.id,
                        at: generated_at,
                        why: Retire::Absent,
                    })
            })
        })
        .collect();
    retirements.sort_by_key(|r| (r.at, r.connection));
    retirements
}
/// What the import switched off retires (spec #131 §9.2): every live
/// import, that is, each imported connection with no `removed_at`, on the map
/// or not, at the switch's change time (`now` if it has none).
pub fn plan_switch_off(state: &MapState, now: Timestamp) -> Vec<Retirement> {
    let at = state.eve_scout_import.changed_at.unwrap_or(now);
    state
        .connections
        .values()
        .filter(|c| entry_of(c).is_some() && c.removed_at.is_none())
        .map(|c| Retirement {
            connection: c.id,
            at,
            why: Retire::Off,
        })
        .collect()
}

/// The markers an import of `entry` leaves on its connection (§6.1).
fn markers_of(entry: &Entry) -> SourceMarkers {
    SourceMarkers {
        updated_at: Some(entry.updated_at),
        in_system: Some(entry.far),
        in_sig: Some(entry.far_sig),
        wh_type: Some(entry.wh_type.clone()),
        exits_outward: Some(entry.exits_outward),
    }
}
