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
//! An entry is skipped ([`Skip`]) when it has expired; when a shown
//! connection without its `/source` already claims either of its
//! signatures (or is its connection); when its connection, its far system
//! or its hub is removed; and, to be added, unless it **touches** the map:
//! its hub or far system is reached from a home over open connections
//! (the walk cascade removal uses). Imports carry reach, so touch repeats
//! to a fixed point.
//!
//! # Retirement (§7)
//!
//! [`plan_retirement`] picks the imports whose entry has left the feed: by
//! the map's own clock (Expired), or by absence from a copy generated after
//! the newest one this installation saw listing it ([`Listings`]);
//! [`MapDocument::retire_eve_scout`] writes ADR 0011's removal for each,
//! with `/source_dismissed_at`. The import never clears a `removed_at`, so
//! a stale copy can't bring a retired import back.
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

use std::collections::BTreeMap;
use std::fmt;
use std::time::Duration;

use crate::cascade::{is_shown, reached_from_homes};
use crate::hole::{merged_connection, merged_twin};
use crate::wormhole::EOL_4H_LIFETIME;
use crate::wormhole::{HoleTypes, LifeStatus, estimate};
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
    /// A shown connection without this entry's `/source` already claims
    /// one of its signatures, or is its connection (§2.3).
    ClaimedElsewhere(ConnectionId),
    /// Its connection, far system or hub carries `removed_at` (§2.4). A
    /// removed hub blocks too, until a far-side touch can add it again
    /// (§8.3, #239).
    Removed,
    /// Neither its hub nor its far system is reached from a home (§2.5).
    NotTouching,
    /// It is already imported, and the copy carries no scout edit newer
    /// than the one last applied: nothing to write.
    Imported,
    /// Its imported connection is collapsed: frozen, so the feed writes
    /// nothing onto it until the collapse is undone (§6.4).
    Collapsed,
    /// The copy lists the same connection under a greater `id` too.
    Relisted,
    /// The map has the import switched off (§9.2).
    Off,
}

/// What the import does with one entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EntryAction {
    /// Write it as a new imported connection (§4), with an EOL 4h report
    /// if a scout reported it EOL (§5.2).
    Create(Entry),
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
    /// and add its ends the switch removed again.
    Restore(Entry),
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
            _ => None,
        })
    }
}

/// What importing `entries` into the map in `state` at `now` writes: each
/// entry's [`EntryAction`]. Touch repeats to a fixed point: an entry it
/// takes carries reach to its hub and far system, and so on.
pub fn plan_import(state: &MapState, entries: &[Entry], now: Timestamp) -> ImportPlan {
    if !import_on(state) {
        let actions = entries
            .iter()
            .map(|entry| EntryAction::Skip(entry.id, Skip::Off))
            .collect();
        return ImportPlan { actions };
    }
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
                Decision::Follow(changes) => {
                    *action = Some(EntryAction::Follow(entry.clone(), changes));
                }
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
                    if let Some(c) = planned.connections.get_mut(&id) {
                        c.removed_at = None;
                    }
                    for system in [entry.hub, entry.far] {
                        if let Some(s) = planned.systems.get_mut(&system) {
                            s.removed_at = None;
                        }
                    }
                    *action = Some(EntryAction::Restore(entry.clone()));
                    grew = true;
                }
                Decision::ScoutEol { report } => {
                    *action = Some(EntryAction::ScoutEol {
                        entry: entry.clone(),
                        report,
                    })
                }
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
    /// Apply its scout EOL to its imported connection.
    ScoutEol {
        report: bool,
    },
    /// Add it, if it touches the map.
    Add,
    Follow(Changes),
    Repoint(ConnectionId),
    /// Restore its switch-retired imported connection.
    Restore(ConnectionId),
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
    // Its imported connection: founded on the hub signature, carrying its
    // `/source`. Where the far system leads may have moved since.
    let hub_key = entry.hub_key();
    let imported = |c: &&Connection| ours(c) && c.id.founding_signature() == Some(&hub_key);
    if let Some(current) = state
        .connections
        .values()
        .filter(imported)
        .find(|c| is_shown(state, c))
    {
        // Frozen (§6.4): no follow-up, EOL report or re-point.
        if current.is_collapsed() {
            return Decision::Skip(Skip::Collapsed);
        }
        return match (
            follow(current, entry, removed(entry.far)),
            scout_eol(current, entry),
        ) {
            // A scout's EOL bumps `updated_at` too: both are applied.
            (Decision::Follow(changes), Decision::ScoutEol { report }) => {
                Decision::Follow(Changes {
                    scout_eol: Some(report),
                    ..changes
                })
            }
            (Decision::Skip(Skip::Imported), eol) => eol,
            (decision, _) => decision,
        };
    }
    if let Some(off) = state
        .connections
        .values()
        .find(|c| imported(c) && c.removed_at.is_some() && c.source_off_at.is_some())
    {
        return Decision::Restore(off.id);
    }
    if state.connections.values().any(|c| imported(&c)) {
        // Hidden: a removal, or a removed end, stands (§2.4, §6.3).
        return Decision::Skip(Skip::Removed);
    }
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

/// What following `entry` writes on `current`, its shown, open imported
/// connection (§6.1–§6.3): nothing unless the entry is newer than the one
/// last applied; a re-point if the far system moved (unless the new one is
/// removed, `far_removed`); else the fields whose feed value changed.
fn follow(current: &Connection, entry: &Entry, far_removed: bool) -> Decision {
    let last = &current.markers;
    if last.updated_at.is_some_and(|at| entry.updated_at <= at) {
        return Decision::Skip(Skip::Imported);
    }
    let leads_to = current.other_end(entry.hub);
    if last.in_system != Some(entry.far) && leads_to != Some(entry.far) {
        if far_removed {
            return Decision::Skip(Skip::Removed);
        }
        return Decision::Repoint(current.id);
    }
    Decision::Follow(Changes {
        far_sig: last.in_sig != Some(entry.far_sig),
        holes: last.wh_type.as_ref() != Some(&entry.wh_type)
            || last.exits_outward != Some(entry.exits_outward),
        scout_eol: None,
    })
}

/// What `entry`'s scout EOL does on `connection`, already imported from it
/// (§5.4, §5.5): nothing unless it is newer than the one last applied;
/// then a report only if it is newer than the connection's.
fn scout_eol(connection: &Connection, entry: &Entry) -> Decision {
    let Some(report) = entry.scout_eol_report() else {
        return Decision::Skip(Skip::Imported);
    };
    if connection.source_eol_at.is_some_and(|at| at >= report.at) {
        return Decision::Skip(Skip::Imported);
    }
    let newer = connection
        .eol
        .as_ref()
        .is_none_or(|current| report.cmp_latest(current).is_gt());
    Decision::ScoutEol { report: newer }
}

fn millis(duration: Duration) -> i64 {
    i64::try_from(duration.as_millis()).unwrap_or(i64::MAX)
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
}

impl Listings {
    /// Notes a good copy generated at `generated_at` listing `entries`.
    /// Copies can arrive out of order: an older one changes nothing for an
    /// entry a newer one listed. Forgets connections no copy has listed for
    /// [`LISTINGS_KEPT`].
    pub fn record(&mut self, generated_at: Timestamp, entries: &[Entry]) {
        for entry in entries {
            self.newest
                .entry(entry.connection_id())
                .and_modify(|at| *at = (*at).max(generated_at))
                .or_insert(generated_at);
        }
        let newest = self.newest.values().copied().max().unwrap_or(generated_at);
        self.newest
            .retain(|_, at| at.0 > newest.0.max(generated_at.0) - LISTINGS_KEPT);
    }

    /// The generation time of the newest copy seen listing `connection`
    /// (under any entry `id`), if any.
    pub fn newest(&self, connection: &ConnectionId) -> Option<Timestamp> {
        self.newest.get(connection).copied()
    }

    /// Whether a copy generated at `generated_at` that this installation
    /// has noted ([`Listings::record`]) leaves `connection` out, first seen
    /// at `first_seen`: it was generated after the newest copy listing it,
    /// or, with none seen, at least 1 h after `first_seen`.
    pub fn misses(
        &self,
        connection: &ConnectionId,
        first_seen: Timestamp,
        generated_at: Timestamp,
    ) -> bool {
        match self.newest(connection) {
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
/// §7.2), earliest first: every shown one the map's lifetime model judges
/// Expired (collapsed ones have no estimate), and, with `copy` (a good
/// copy's generation time and this installation's [`Listings`], which
/// have noted it), every shown one that copy leaves out. When both apply,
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
        .filter(|c| entry_of(c).is_some() && is_shown(state, c))
        .filter_map(|c| {
            // The hole as the view shows it: with a member's jump-mapped
            // twin, its reports count too.
            let shown = merged_twin(state, &c.id)
                .and_then(|twin| state.connections.get(&twin))
                .map(|twin| merged_connection(c, twin));
            let expired = estimate(shown.as_ref().unwrap_or(c), hole_types, now)
                .filter(|e| e.status == LifeStatus::Expired)
                .map(|e| Retirement {
                    connection: c.id,
                    at: e.expires_at,
                    why: Retire::Expired,
                });
            expired.or_else(|| {
                let (generated_at, listings) = copy?;
                listings
                    .misses(&c.id, c.first_seen, generated_at)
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
/// import, that is, each imported connection with no `removed_at`, shown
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
