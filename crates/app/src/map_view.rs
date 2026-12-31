//! Builds the `active_map_view` topic from a map's state, resolving what each
//! card shows through static data (`polarized-sde`).

use std::collections::{BTreeMap, BTreeSet};

use polarized_runtime::{
    Cascade, CascadeError, Chain, Chains, Connection, ConnectionId, EndNarrowing, HoleType,
    HoleTypes, Kept, MapId, MapState, Narrowing, PairFacts, PasteScope, Provenance, Reason, SigId,
    Signature, SignatureGroup, SignatureKey, Space, SystemId, TargetClass, Timestamp, Wormhole,
    cascade_removal, chains, check_lead_to, claimants, claimed_by, classify, conflict_cascade,
    connections_on_map, entry_of, eve_scout_actor, hole_of, hole_type_matches, is_claimed,
    is_conflicting, is_on_map, missing_cascade, narrow_connection, narrow_signature,
    open_connections, repoint_cascade, signature_cascade, signature_expires_at, sparing_signatures,
    stands_alone, unknown_systems,
};
use polarized_sde::{EffectKind, Sde};

use crate::topic::{
    Claimant, ConnectionLine, DeadEnds, EolReport, EstimateTimes, EveScoutImport, FarEnd,
    FarSystem, FollowedCharacter, HoleTypeDetails, KeepChoice, KeptBy, KeptChain, Kilograms,
    MapView, MassReport, OpenConnection, PastePreview, PossibleHoleType, RemovalOffer,
    RemovalPreview, RemovalTrigger, RepointPreview, Reported, RouteConnection, SeenReports,
    SignatureLine, Size, Static, SystemCard, SystemHit, UnknownSystem, UtcMillis, WormholeLine,
};

/// How many systems a search returns at most.
const SEARCH_LIMIT: usize = 20;

/// What a view takes from who is online where, as this member knows it.
#[derive(Debug, Clone, Default)]
pub(crate) struct FromPresence {
    /// The systems with an online character in them.
    pub(crate) online: BTreeSet<SystemId>,
    /// What keeps chains without an anchor.
    pub(crate) kept: Kept,
    /// The selected system, which can be that of the followed character.
    pub(crate) selected: Option<SystemId>,
    pub(crate) followed: Option<FollowedCharacter>,
}

impl FromPresence {
    fn chains(&self, state: &MapState) -> Chains {
        chains(state, &self.online).with_kept(&self.kept)
    }
}

/// The view of the map `map_id` in `state`: its chains that show with
/// `presence`, with what `presence` has selected and followed, each only if
/// its system is showing, and `offers` as the signatures offered for removal
/// in each system. With it comes what tells whether other presence would
/// change it. What isn't in `state`, such as `may_edit_homes`, is for the
/// caller to set.
pub(crate) fn build(
    map_id: MapId,
    state: &MapState,
    presence: &FromPresence,
    offers: &BTreeMap<SystemId, RemovalOffer>,
) -> (MapView, Built) {
    let chains = presence.chains(state);
    let homes: Vec<SystemId> = state
        .homes
        .as_ref()
        .map(|h| h.as_slice().to_vec())
        .unwrap_or_default();
    let systems = chains
        .showing()
        .map(|id| {
            let mut card = card(id);
            if let Some(s) = state.systems.get(&id) {
                card.label = s.label.clone();
                card.notes = s.notes.clone();
                // A removed system's pin keeps it nowhere.
                card.pinned = s.pinned && s.removed_at.is_none();
            }
            card.home = homes.contains(&id);
            card.can_remove = stands_alone(state, id);
            card.signatures = state
                .signatures
                .values()
                .filter(|sig| sig.system_id == id)
                .map(|sig| {
                    let unknown =
                        sig.group == SignatureGroup::Wormhole && !is_claimed(state, &sig.key());
                    let far_end = far_end(state, &homes, id, &sig.sig_id);
                    let can_lead_to = (unknown || far_end.is_some())
                        && check_lead_to(state, &sig.key(), None).is_ok();
                    let known = if unknown {
                        row_known(sig)
                    } else {
                        RowKnown {
                            warning: claimed_by(state, &sig.key())
                                .and_then(|id| state.connections.get(&id))
                                .is_some_and(|c| {
                                    connection_narrowing(state, &hole_of(state, c)).has_warning()
                                }),
                            ..RowKnown::default()
                        }
                    };
                    SignatureLine {
                        sig_id: sig.sig_id.to_string(),
                        scan_group: sig.scan_group.into(),
                        group: sig.group.into(),
                        name: sig.name.clone(),
                        far_end,
                        unknown,
                        can_lead_to,
                        expires_at: unknown.then(|| expires_at(sig)),
                        eol_reported: sig.eol.as_ref().filter(|_| unknown).map(eol_report),
                        hole_type: known.hole_type,
                        class: known.class,
                        size: known.size,
                        warning: known.warning,
                        conflict: conflict(state, &homes, &sig.key()),
                    }
                })
                .collect();
            card.offered_for_removal = offers.get(&id).cloned();
            card
        })
        .collect::<Vec<_>>();
    // Both ends are in the same chain.
    let joining: Vec<Connection> = connections_on_map(state)
        .filter(|c| chains.is_showing(c.id.low()))
        .collect();
    let systems = mark_imports(systems, &joining);
    let all_dead_ends = dead_ends(&systems, &joining);
    let dead_ends = group_dead_ends(&all_dead_ends, &presence.online);
    let connections = joining.iter().map(|c| connection_line(state, c)).collect();
    let unknowns = unknown_systems(state)
        .filter(|sig| chains.is_showing(sig.system_id))
        .map(unknown_system)
        .collect();
    let all_dead_ends = all_dead_ends.into_keys().collect();
    let shown = Shown::of(&chains, presence, &all_dead_ends);
    let view = MapView {
        map_id: map_id.into(),
        name: state.meta.name.to_string(),
        homes: homes.iter().map(|h| h.0).collect(),
        may_edit_homes: true,
        systems,
        connections,
        unknowns,
        selected: shown.selected.map(|id| id.0),
        picks: 0,
        followed: shown.followed.clone(),
        removal: None,
        prompts: Vec::new(),
        classes: TargetClass::all().map(TargetClass::short_name).collect(),
        sizes: polarized_runtime::Size::all().map(Size::from).to_vec(),
        dead_ends,
        kept_chains: shown.kept.clone(),
        eve_scout_import: EveScoutImport {
            on: state.eve_scout_import.on,
            changed_at: state.eve_scout_import.changed_at.map(UtcMillis::from),
        },
    };
    let built = Built {
        dead_ends: all_dead_ends,
        shown,
    };
    (view, built)
}

/// What presence came to on a view, as it was built, to tell when the view has
/// to be built again (D47 of #745).
#[derive(Debug)]
pub(crate) struct Built {
    /// The view's dead ends, all of them in their groups (spec #131 §12.3).
    dead_ends: BTreeSet<SystemId>,
    shown: Shown,
}

impl Built {
    /// Whether `presence` changes the view, which was built from the map
    /// `state`. A character that moves within a chain that shows anyway, or
    /// logs in there, doesn't, unless it enters or leaves a dead end or is
    /// followed.
    pub(crate) fn is_outdated(&self, state: &MapState, presence: &FromPresence) -> bool {
        let chains = presence.chains(state);
        Shown::of(&chains, presence, &self.dead_ends) != self.shown
    }
}

/// Everything on a view that depends on presence.
#[derive(Debug, PartialEq, Eq)]
struct Shown {
    /// The systems showing, dead ends too.
    systems: BTreeSet<SystemId>,
    /// The chains showing that nothing anchors.
    kept: Vec<KeptChain>,
    /// The dead ends with a card of their own, as an online character is in
    /// them (#400).
    unfolded: BTreeSet<SystemId>,
    selected: Option<SystemId>,
    followed: Option<FollowedCharacter>,
}

impl Shown {
    fn of(chains: &Chains, presence: &FromPresence, dead_ends: &BTreeSet<SystemId>) -> Self {
        let FromPresence {
            online,
            kept: _,
            selected,
            followed,
        } = presence;
        let followed = followed.clone();
        Self {
            systems: chains.showing().collect(),
            kept: chains.iter().filter_map(kept_chain).collect(),
            unfolded: dead_ends.intersection(online).copied().collect(),
            selected: selected.filter(|system| chains.is_showing(*system)),
            followed: followed.filter(|f| chains.is_showing(SystemId(f.system))),
        }
    }
}

/// `chain` if it shows although nothing anchors it, with why.
fn kept_chain(chain: &Chain) -> Option<KeptChain> {
    let by = match chain.reasons.first()? {
        Reason::Home | Reason::Pin | Reason::Character => return None,
        Reason::Wait { until } => KeptBy::Wait {
            hides_at: (*until).into(),
        },
    };
    let systems = chain.systems.iter().map(|s| s.0).collect();
    Some(KeptChain { systems, by })
}

/// The preview of removing connection `start` by hand, keeping `keep` if
/// neither end reaches a home (#84 §2, §6). Before an end is kept, that
/// case previews only the connection, with the choice to make.
pub(crate) fn removal_preview(
    state: &MapState,
    start: ConnectionId,
    keep: Option<SystemId>,
) -> Result<RemovalPreview, CascadeError> {
    let (cascade, asked) = match cascade_removal(state, start, keep) {
        Ok(cascade) => {
            let asked = keep.is_some() && cascade_removal(state, start, None).is_err();
            (Some(cascade), asked)
        }
        Err(CascadeError::NoHomeReached { .. }) => (None, true),
        Err(e) => return Err(e),
    };
    let choice = asked.then(|| KeepChoice {
        ends: [start.low().0, start.high().0],
        kept: cascade.as_ref().and(keep).map(|s| s.0),
    });
    let from = cascade
        .as_ref()
        .and_then(|c| {
            c.surviving_ends
                .iter()
                .copied()
                .find(|_| c.surviving_ends.len() == 1)
        })
        .unwrap_or(start.low());
    let sig_id = state
        .connections
        .get(&start)
        .and_then(|c| c.wormhole_in(from)?.sig_id.as_ref())
        .map(SigId::to_string);
    let trigger = RemovalTrigger::Connection {
        connection: start.to_string(),
    };
    Ok(preview(
        start,
        from,
        sig_id,
        cascade.as_ref(),
        choice,
        trigger,
    ))
}

/// The preview of removing claimed signature `key` with Remove in its row
/// (#84 §6): the cascade removal from the connection that claims it, read
/// from the signature's system ("Removing ABC-123 (to J150401)"). There is
/// never a Keep choice: with no home reached, that system is the anchor.
pub(crate) fn signature_removal_preview(
    state: &MapState,
    key: &SignatureKey,
) -> Result<RemovalPreview, CascadeError> {
    let cascade = signature_cascade(state, key)?;
    let start = *cascade
        .starts
        .first()
        .expect("a signature cascade starts from its connection");
    let trigger = RemovalTrigger::Signature {
        system: key.system_id.0,
        sig_id: key.sig_id.to_string(),
    };
    Ok(preview(
        start,
        key.system_id,
        Some(key.sig_id.to_string()),
        Some(&cascade),
        None,
        trigger,
    ))
}

/// The preview of correcting founding signature `key` (spec #100 §8):
/// the cascade removal from the connection founded on it, read from the
/// signature's system, worked out as if it already led to `target` (or
/// with `None`, "Unknown"). The signature is kept.
pub(crate) fn repoint_preview(
    state: &MapState,
    key: &SignatureKey,
    target: Option<SystemId>,
) -> Result<RemovalPreview, CascadeError> {
    let cascade = repoint_cascade(state, key, target)?;
    let start = *cascade
        .starts
        .iter()
        .find(|s| s.founding_signature() == Some(key))
        .expect("a re-point starts from the connection founded on the signature");
    let mut removal = preview(
        start,
        key.system_id,
        Some(key.sig_id.to_string()),
        Some(&cascade),
        None,
        RemovalTrigger::LeadsTo {
            system: key.system_id.0,
            sig_id: key.sig_id.to_string(),
        },
    );
    removal.repoint = Some(RepointPreview {
        to: target.map(|t| t.0),
        to_name: target.map(system_name),
    });
    Ok(removal)
}

/// The preview of fixing conflicting claim `key` by keeping `keep`
/// (`None`: neither, spec #100 §9.5): the cascade removal from each losing
/// claimant founded on it, read from the signature's system, which keeps
/// the signature. It reads as re-pointing the signature at the kept
/// claimant's far end, or as "Unknown". [`CascadeError::NotClaimed`] when
/// no founding claimant loses: the fix is then plain edits, with nothing to
/// preview.
pub(crate) fn conflict_preview(
    state: &MapState,
    key: &SignatureKey,
    keep: Option<ConnectionId>,
) -> Result<RemovalPreview, CascadeError> {
    let cascade = conflict_cascade(state, key, keep)?;
    let start = *cascade
        .starts
        .iter()
        .find(|s| s.founding_signature() == Some(key))
        .unwrap_or_else(|| {
            cascade
                .starts
                .first()
                .expect("a cascade has a starting connection")
        });
    let mut removal = preview(
        start,
        key.system_id,
        Some(key.sig_id.to_string()),
        Some(&cascade),
        None,
        RemovalTrigger::Conflict {
            system: key.system_id.0,
            sig_id: key.sig_id.to_string(),
        },
    );
    let to = keep.map(|k| other_end(k, key.system_id));
    removal.repoint = Some(RepointPreview {
        to: to.map(|t| t.0),
        to_name: to.map(system_name),
    });
    Ok(removal)
}

/// The preview of a paste's Remove of the missing signatures `sig_ids` of
/// `system` (#84 §6): what those `scope` takes take together: all of them,
/// or only those that take no systems. Read from `system`;
/// [`CascadeError::NotClaimed`] if none of them is claimed, as that Remove
/// is a plain delete.
pub(crate) fn missing_removal_preview(
    state: &MapState,
    system: SystemId,
    sig_ids: &BTreeSet<SigId>,
    scope: PasteScope,
) -> Result<RemovalPreview, CascadeError> {
    let all = missing_cascade(state, system, sig_ids)?;
    let Some(&first) = all.cascade.starts.first() else {
        return Err(CascadeError::NotClaimed { system });
    };
    let sparing = sparing_signatures(state, system, sig_ids);
    let split = !sparing.is_empty() && sparing.len() < all.signatures.len();
    let shown = match scope {
        PasteScope::All => all.clone(),
        PasteScope::OnlySparing => missing_cascade(state, system, &sparing)?,
    };
    let start = shown.cascade.starts.first().copied().unwrap_or(first);
    // Named only when the one signature going is claimed by `start`'s hole
    // alone, so "ABC-123 (to `to`)" reads true.
    let sig_id = match shown.signatures.iter().collect::<Vec<_>>()[..] {
        [(one, claimed)]
            if claimed.contains(&start) && claimed.iter().all(|c| c.same_pair(&start)) =>
        {
            Some(one.to_string())
        }
        _ => None,
    };
    let trigger = RemovalTrigger::Paste { system: system.0 };
    let mut removal = preview(start, system, sig_id, Some(&shown.cascade), None, trigger);
    removal.paste = Some(PastePreview {
        missing: all.signatures.keys().map(SigId::to_string).collect(),
        sparing: split.then(|| sparing.iter().map(SigId::to_string).collect()),
        going: shown.signatures.keys().map(SigId::to_string).collect(),
        scope: scope.into(),
    });
    Ok(removal)
}

/// A [`RemovalPreview`] of `cascade` (or of only `start`, before an end is
/// kept), read from end `from`.
fn preview(
    start: ConnectionId,
    from: SystemId,
    sig_id: Option<String>,
    cascade: Option<&Cascade>,
    choice: Option<KeepChoice>,
    trigger: RemovalTrigger,
) -> RemovalPreview {
    let to = other_end(start, from);
    let ids = |set: &BTreeSet<SystemId>| set.iter().map(|s| s.0).collect();
    RemovalPreview {
        connection: start.to_string(),
        from: from.0,
        to: to.0,
        sig_id,
        systems: cascade.map(|c| ids(&c.systems)).unwrap_or_default(),
        connections: cascade.map_or_else(
            || vec![start.to_string()],
            |c| c.connections.iter().map(ConnectionId::to_string).collect(),
        ),
        lone_pins: cascade.map(|c| ids(&c.lone_pins)).unwrap_or_default(),
        keep: choice,
        paste: None,
        repoint: None,
        trigger,
    }
}

/// Where signature `sig_id` in `system` leads, if a connection's wormhole in
/// `system` claims it.
fn far_end(
    state: &MapState,
    homes: &[SystemId],
    system: SystemId,
    sig_id: &SigId,
) -> Option<FarEnd> {
    let key = SignatureKey {
        system_id: system,
        sig_id: *sig_id,
    };
    let c = &hole_of(state, state.connections.get(&claimed_by(state, &key)?)?);
    let far = other_end(c.id, system);
    let near_wormhole = c.wormhole_in(system)?;
    let far_wormhole = c.wormhole_in(far)?;
    // Entered, else inferred (#259).
    let hole_type = near_wormhole.hole_type.clone().or_else(|| {
        let [low, high] = connection_narrowing(state, c).ends;
        if system == c.id.low() { low } else { high }.inferred
    });
    Some(FarEnd {
        connection_id: c.id.to_string(),
        hole_type: hole_type.as_ref().map(HoleType::to_string),
        system: far_system(state, homes, far),
        size: polarized_runtime::connection_size(c, Sde::embedded()).map(Size::from),
        collapsed: c.collapsed.is_some(),
        far_sig_id: far_wormhole.sig_id.as_ref().map(SigId::to_string),
        founding: c.id.founding_signature() == Some(&key),
    })
}

/// System `id` as the far end of a connection.
fn far_system(state: &MapState, homes: &[SystemId], id: SystemId) -> FarSystem {
    let card = card(id);
    FarSystem {
        id: id.0,
        name: card.name,
        class: card.class,
        label: state.systems.get(&id).and_then(|s| s.label.clone()),
        home: homes.contains(&id),
    }
}

/// The claimants of signature `key` if it is a conflicting claim (spec
/// #100 §9), each with where it leads; empty if it isn't.
fn conflict(state: &MapState, homes: &[SystemId], key: &SignatureKey) -> Vec<Claimant> {
    let all = claimants(state, key);
    if all.len() < 2 {
        return Vec::new();
    }
    all.into_iter()
        .map(|id| Claimant {
            connection_id: id.to_string(),
            system: far_system(state, homes, other_end(id, key.system_id)),
        })
        .collect()
}

/// `systems` with EVE-Scout's hubs and import-only systems marked, from
/// the connections on the map, `joining` (spec #131 §12.1, §12.2). A hub is a
/// system an import is founded in (on its hub-side signature, ADR 0010),
/// so any hub the feed adds is one. An import-only system has at least one
/// connection on the map, all of them imports, and is no home, pin or hub.
fn mark_imports(mut systems: Vec<SystemCard>, joining: &[Connection]) -> Vec<SystemCard> {
    let mut hubs = BTreeSet::new();
    let mut imported_at = BTreeSet::new();
    let mut ordinary_at = BTreeSet::new();
    for c in joining {
        let ends = [c.id.low().0, c.id.high().0];
        if entry_of(c).is_some() {
            imported_at.extend(ends);
            hubs.extend(c.id.founding_signature().map(|k| k.system_id.0));
        } else {
            ordinary_at.extend(ends);
        }
    }
    for card in &mut systems {
        card.hub = hubs.contains(&card.id);
        card.import_only = imported_at.contains(&card.id)
            && !ordinary_at.contains(&card.id)
            && !(card.hub || card.home || card.pinned);
    }
    systems
}

/// The dead ends among `systems`, marked by [`mark_imports`], each with
/// its hub: the import-only systems whose one connection in `joining` goes to
/// a hub (spec #131 §12.3).
fn dead_ends(systems: &[SystemCard], joining: &[Connection]) -> BTreeMap<SystemId, u32> {
    let hubs: BTreeSet<u32> = systems.iter().filter(|s| s.hub).map(|s| s.id).collect();
    systems
        .iter()
        .filter(|s| s.import_only)
        .filter_map(|card| {
            let mut far = joining
                .iter()
                .filter(|c| c.id.low().0 == card.id || c.id.high().0 == card.id)
                .map(|c| other_end(c.id, SystemId(card.id)).0);
            match (far.next(), far.next()) {
                (Some(hub), None) if hubs.contains(&hub) => Some((SystemId(card.id), hub)),
                _ => None,
            }
        })
        .collect()
}

/// Each hub's group of the dead ends `dead_ends`, ordered by hub and
/// counted by class, but for those with an online character in them, in
/// `present`: they show as cards of their own (#400).
fn group_dead_ends(
    dead_ends: &BTreeMap<SystemId, u32>,
    present: &BTreeSet<SystemId>,
) -> Vec<DeadEnds> {
    let mut groups: BTreeMap<u32, DeadEnds> = BTreeMap::new();
    // `dead_ends` is ordered by ID, so each group's systems are too.
    for (&system, &hub) in dead_ends.iter().filter(|(s, _)| !present.contains(s)) {
        let group = groups.entry(hub).or_insert_with(|| DeadEnds {
            hub,
            systems: Vec::new(),
            hs: 0,
            ls: 0,
            ns: 0,
            wh: 0,
        });
        group.systems.push(system.0);
        let class = Sde::embedded().system(system).and_then(|s| s.class);
        *match class {
            Some(TargetClass::HighSec) => &mut group.hs,
            Some(TargetClass::LowSec) => &mut group.ls,
            Some(TargetClass::NullSec | TargetClass::Pochven) => &mut group.ns,
            _ => &mut group.wh,
        } += 1;
    }
    groups.into_values().collect()
}

/// The end of connection `id` that isn't `end`.
fn other_end(id: ConnectionId, end: SystemId) -> SystemId {
    if end == id.low() { id.high() } else { id.low() }
}

/// Connection `c`'s estimate as a topic carries it. Its times don't depend on
/// the time it is made for, only its status does. A topic carries just the
/// times, so it never goes stale; the UI works the status out from them on
/// its 1 s tick.
fn line_estimate(c: &Connection) -> Option<EstimateTimes> {
    polarized_runtime::estimate(c, Sde::embedded(), Timestamp(0)).map(times)
}

fn connection_line(state: &MapState, c: &Connection) -> ConnectionLine {
    let (low, high) = (c.id.low(), c.id.high());
    // What the pair's facts infer (#259), worked out on read, never written.
    let narrowing = connection_narrowing(state, c);
    let size = PairSize::of(c, &narrowing);
    let [low_end, high_end] = &narrowing.ends;
    let no_type_fits = narrowing.no_pair_fits;
    ConnectionLine {
        id: c.id.to_string(),
        a: low.0,
        b: high.0,
        collapsed: c.collapsed.is_some(),
        a_wormhole: wormhole_line(
            state,
            c,
            ConnectionEnd {
                system: low,
                wormhole: &c.low_wormhole,
                far: high,
            },
            low_end,
            no_type_fits,
        ),
        b_wormhole: wormhole_line(
            state,
            c,
            ConnectionEnd {
                system: high,
                wormhole: &c.high_wormhole,
                far: low,
            },
            high_end,
            no_type_fits,
        ),
        first_seen: c.first_seen.into(),
        reported: Reported {
            eol: c.eol.as_ref().map(eol_report),
            mass: c.mass.as_ref().map(mass_report),
            collapsed: c.collapsed.as_ref().map(|r| r.at.into()),
        },
        estimate: line_estimate(c),
        size: size.value,
        size_inferred: size.inferred,
        size_given: size.given,
        overridden_size: size.overridden,
        warning: narrowing.has_warning(),
        eve_scout_entry: entry_of(c).map(|id| id.to_string()),
    }
}

/// Narrows connection `c`'s wormhole pair (#259) with what was set by hand
/// on the signatures claimed at its ends, so it carries the warnings
/// (#261). A collapsed connection shows no size, so its overridden size
/// has nothing to clear and warns of nothing.
fn connection_narrowing(state: &MapState, c: &Connection) -> Narrowing {
    let claimed_class = |system: SystemId| {
        let key = SignatureKey {
            system_id: system,
            sig_id: c.wormhole_in(system)?.sig_id?,
        };
        state.signatures.get(&key)?.class
    };
    let mut narrowing = narrow_connection(
        c,
        [claimed_class(c.id.low()), claimed_class(c.id.high())],
        Sde::embedded(),
    );
    if c.collapsed.is_some() {
        narrowing.overridden_size = None;
    }
    narrowing
}

/// A connection's size as its line shows it (#259): the pair's, as
/// [`polarized_runtime::connection_size`] gives it, and whether it is
/// inferred or given by a hole type. Nothing once it is collapsed.
#[derive(Debug, Clone, Copy, Default)]
struct PairSize {
    value: Option<Size>,
    inferred: bool,
    given: bool,
    /// The hand-set size an entered type overrides (#261).
    overridden: Option<Size>,
}

impl PairSize {
    fn of(c: &Connection, narrowing: &Narrowing) -> Self {
        match narrowing.size.filter(|_| c.collapsed.is_none()) {
            Some(size) => Self {
                value: Some(size.value.into()),
                inferred: size.provenance == Provenance::Inferred,
                given: size.provenance == Provenance::Given,
                overridden: narrowing.overridden_size.map(Size::from),
            },
            None => Self::default(),
        }
    }
}

/// The unknown system of unclaimed wormhole signature `sig`, with what was
/// seen on it (ADR 0009) and what that infers (#258), never written.
fn unknown_system(sig: &Signature) -> UnknownSystem {
    let sde = Sde::embedded();
    let estimate = polarized_runtime::signature_estimate(sig, sde, Timestamp(0)).map(times);
    let narrowing = narrow_signature(sig, sde);
    let [near, _] = &narrowing.ends;
    let class_is = |p| near.class.is_some_and(|c| c.provenance == p);
    let size_is = |p| narrowing.size.is_some_and(|s| s.provenance == p);
    UnknownSystem {
        system: sig.system_id.0,
        sig_id: sig.sig_id.to_string(),
        hole_type: hole_type(sig),
        inferred_hole_type: near.inferred.as_ref().map(HoleType::to_string),
        class: near.class.map(|c| c.value.short_name()),
        class_inferred: class_is(Provenance::Inferred),
        class_given: class_is(Provenance::Given),
        first_seen: sig.created_at.into(),
        expires_at: expires_at(sig),
        reported: SeenReports {
            eol: sig.eol.as_ref().map(eol_report),
            mass: sig.mass.as_ref().map(mass_report),
        },
        estimate,
        size: narrowing.size.map(|s| Size::from(s.value)),
        size_inferred: size_is(Provenance::Inferred),
        size_given: size_is(Provenance::Given),
        possible_hole_types: possible_hole_types(sig.hole_type.as_ref(), near),
        no_type_fits: narrowing.no_pair_fits,
        overridden_class: near.overridden_class.map(TargetClass::short_name),
        overridden_size: narrowing.overridden_size.map(Size::from),
        warning: narrowing.has_warning(),
    }
}

/// The possible hole types (#257) of a wormhole end with `entered` its
/// entered type and `end` what narrowing works out for it, as chips. Once
/// a type is entered or inferred, there is no choice to offer: `None`.
fn possible_hole_types(
    entered: Option<&HoleType>,
    end: &EndNarrowing,
) -> Option<Vec<PossibleHoleType>> {
    (entered.is_none() && end.inferred.is_none()).then(|| {
        end.possible
            .iter()
            .map(|p| PossibleHoleType {
                code: p.hole_type.to_string(),
                is_static: p.is_static,
            })
            .collect()
    })
}

/// The hole type seen on unclaimed wormhole signature `sig`, as its
/// unknown system shows it.
fn hole_type(sig: &Signature) -> Option<String> {
    sig.hole_type.as_ref().map(HoleType::to_string)
}

/// What a [`SignatureLine`] has of its wormhole (#260), beside where it
/// leads, and whether it has a warning (#261).
#[derive(Debug, Clone, Default)]
struct RowKnown {
    hole_type: Option<String>,
    class: Option<String>,
    size: Option<Size>,
    warning: bool,
}

/// What the [`SignatureLine`] of unclaimed wormhole signature `sig` has of
/// its wormhole (#260): its hole type, class and size, each entered or else
/// inferred, as its unknown system has them, with nothing to tell which; and
/// whether it has a warning (#261).
fn row_known(sig: &Signature) -> RowKnown {
    let narrowing = narrow_signature(sig, Sde::embedded());
    let [near, _] = &narrowing.ends;
    RowKnown {
        hole_type: sig
            .hole_type
            .as_ref()
            .or(near.inferred.as_ref())
            .map(HoleType::to_string),
        class: near.class.map(|c| c.value.short_name()),
        size: narrowing.size.map(|s| Size::from(s.value)),
        warning: narrowing.has_warning(),
    }
}

/// When unclaimed wormhole signature `sig` expires (spec #100 §2). Like an
/// estimate's times, it doesn't depend on the time the view is built; the
/// UI hides or dims from then on as its clock passes it.
fn expires_at(sig: &Signature) -> UtcMillis {
    signature_expires_at(sig, Sde::embedded()).into()
}

fn eol_report(r: &polarized_runtime::Report<polarized_runtime::EolStage>) -> EolReport {
    EolReport {
        stage: r.value.into(),
        at: r.at.into(),
        by_eve_scout: r.by == eve_scout_actor(),
    }
}

fn mass_report(r: &polarized_runtime::Report<polarized_runtime::MassState>) -> MassReport {
    MassReport {
        mass: r.value.into(),
        at: r.at.into(),
    }
}

/// An estimate's times, which don't depend on the time it was made for.
fn times(e: polarized_runtime::Estimate) -> EstimateTimes {
    EstimateTimes {
        eol4h_at: e.eol4h_at.into(),
        eol1h_at: e.eol1h_at.into(),
        expires_at: e.expires_at.into(),
    }
}

/// One end of a connection: its wormhole in `system`, whose other end is
/// in `far`.
#[derive(Debug, Clone, Copy)]
struct ConnectionEnd<'a> {
    system: SystemId,
    wormhole: &'a Wormhole,
    far: SystemId,
}

/// The wormhole at end `at` of connection `c`, with what narrowing the pair
/// infers for it (`end`, #259) and whether no type fits the pair (#261).
fn wormhole_line(
    state: &MapState,
    c: &Connection,
    at: ConnectionEnd<'_>,
    end: &EndNarrowing,
    no_type_fits: bool,
) -> WormholeLine {
    let ConnectionEnd {
        system,
        wormhole: w,
        far,
    } = at;
    let sde = Sde::embedded();
    let details = w.hole_type.as_ref().and_then(|t| {
        if t.is_k162() {
            // The pair's type decides a K162's lifetime and mass; it leads
            // to the other end's system.
            polarized_runtime::pair_info(c, sde)
                .map(|info| details(info, sde.system(far).and_then(|s| s.class)))
        } else {
            sde.lookup(t).map(|info| details(info, info.target))
        }
    });
    WormholeLine {
        system: system.0,
        sig_id: w.sig_id.as_ref().map(SigId::to_string),
        hole_type: w.hole_type.as_ref().map(HoleType::to_string),
        inferred_hole_type: end.inferred.as_ref().map(HoleType::to_string),
        possible_hole_types: possible_hole_types(w.hole_type.as_ref(), end),
        class: end.class.map(|c| c.value.short_name()),
        no_type_fits,
        overridden_class: end.overridden_class.map(TargetClass::short_name),
        details,
        // The system first: asking of every signature on the map whether it
        // is claimed took most of the time of building the view (#743).
        claimable: state
            .signatures
            .values()
            .filter(|sig| sig.system_id == system && sig.group == SignatureGroup::Wormhole)
            .filter(|sig| !is_claimed(state, &sig.key()))
            .map(|sig| sig.sig_id.to_string())
            .collect(),
        conflict: w.sig_id.is_some_and(|sig_id| {
            is_conflicting(
                state,
                &SignatureKey {
                    system_id: system,
                    sig_id,
                },
            )
        }),
    }
}

fn details(
    info: polarized_runtime::HoleTypeInfo,
    class: Option<polarized_runtime::TargetClass>,
) -> HoleTypeDetails {
    HoleTypeDetails {
        lifetime_minutes: u32::try_from(info.lifetime.as_secs() / 60).unwrap_or(u32::MAX),
        max_mass_kg: Kilograms(info.max_mass_kg),
        max_jump_mass_kg: Kilograms(info.max_jump_mass_kg),
        class: class.map(TargetClass::short_name),
        size: info.size().into(),
    }
}

/// Systems whose name starts with `query` (ignoring case), in name order.
pub(crate) fn search(query: &str) -> Vec<SystemHit> {
    let query = query.trim();
    if query.is_empty() {
        return Vec::new();
    }
    Sde::embedded()
        .search(query)
        .take(SEARCH_LIMIT)
        .map(|s| hit(s.id))
        .collect()
}

fn hit(id: SystemId) -> SystemHit {
    let card = card(id);
    SystemHit {
        id: card.id,
        name: card.name,
        class: card.class,
        region: card.region,
    }
}

/// Systems that a wormhole signature in `system` can lead to ("Leads to",
/// spec #100 §5.3), never `system` itself and never an Abyssal system.
/// First the quick picks: its neighbours on the map whose connection's end
/// in `system` is still open, in name order, all of them for an empty
/// `query`. Then the other systems whose name starts with `query`, as
/// [`search`].
pub(crate) fn search_leads_to(state: &MapState, system: SystemId, query: &str) -> Vec<SystemHit> {
    let query = query.trim().to_lowercase();
    let neighbours: BTreeSet<SystemId> = state
        .connections
        .values()
        .filter(|c| is_on_map(state, c) && c.wormhole_in(system).is_some())
        .map(|c| other_end(c.id, system))
        .collect();
    let mut quick: Vec<SystemHit> = neighbours
        .into_iter()
        .filter(|&t| !open_connections(state, system, t).is_empty())
        .map(hit)
        .filter(|h| h.name.to_lowercase().starts_with(&query))
        .collect();
    quick.sort_by(|a, b| a.name.cmp(&b.name));
    let rest: Vec<SystemHit> = search(&query)
        .into_iter()
        .filter(|h| {
            h.id != system.0
                && classify(SystemId(h.id)) != Space::Abyssal
                && !quick.iter().any(|q| q.id == h.id)
        })
        .collect();
    quick.extend(rest);
    quick
}

/// The hole types a hole type field suggests for `prefix` at `end` (#311),
/// ranked as [`hole_type_matches`]: the end's possible hole types first,
/// as if no type were entered on it, then every other known type in code
/// order. Nothing if the end isn't on the map.
pub(crate) fn search_hole_types(
    state: &MapState,
    end: &WormholeEnd,
    prefix: &str,
) -> Vec<PossibleHoleType> {
    let sde = Sde::embedded();
    let found = match end {
        WormholeEnd::Connection { id, system } => {
            let Some(c) = state.connections.get(id).map(|c| hole_of(state, c)) else {
                return Vec::new();
            };
            // End 0 is the low wormhole, as `PairFacts::of_connection` has it.
            let end = if *system == c.id.low() { 0 } else { 1 };
            if c.wormhole_in(*system).is_none() {
                return Vec::new();
            }
            hole_type_matches(&PairFacts::of_connection(&c), end, prefix, sde)
        }
        WormholeEnd::Unknown(key) => match state.signatures.get(key) {
            Some(sig) => hole_type_matches(&PairFacts::of_signature(sig), 0, prefix, sde),
            None => return Vec::new(),
        },
    };
    found
        .into_iter()
        .map(|p| PossibleHoleType {
            code: p.hole_type.to_string(),
            is_static: p.is_static,
        })
        .collect()
}

/// A wormhole end on the map, as [`search_hole_types`] takes it.
pub(crate) enum WormholeEnd {
    /// The end in `system` of connection `id`.
    Connection { id: ConnectionId, system: SystemId },
    /// The end of the signature with this key.
    Unknown(SignatureKey),
}

/// The connection `id` offered for "Leads to" from a signature in `system`.
pub(crate) fn open_connection(
    state: &MapState,
    id: ConnectionId,
    system: SystemId,
) -> Option<OpenConnection> {
    let c = hole_of(state, state.connections.get(&id)?);
    let far = c.wormhole_in(other_end(id, system))?;
    Some(OpenConnection {
        connection_id: id.to_string(),
        first_seen: c.first_seen.into(),
        hole_type: c
            .wormhole_in(system)?
            .hole_type
            .as_ref()
            .map(HoleType::to_string),
        far_sig_id: far.sig_id.as_ref().map(SigId::to_string),
    })
}

/// The name of `id`, or the ID itself when static data doesn't know it.
pub(crate) fn system_name(id: SystemId) -> String {
    Sde::embedded()
        .system(id)
        .map_or_else(|| id.to_string(), |s| s.name.clone())
}

/// `connection` as a route goes through it out of `from`: what the map shows
/// of it, and whether it is `doubtful`.
pub(crate) fn route_connection(
    state: &MapState,
    connection: &Connection,
    from: SystemId,
    doubtful: bool,
) -> RouteConnection {
    let sig_id = connection.wormhole_in(from).and_then(|w| w.sig_id);
    RouteConnection {
        id: connection.id.to_string(),
        sig_id: sig_id.map(|sig| sig.to_string()),
        size: PairSize::of(connection, &connection_narrowing(state, connection)).value,
        mass: connection.mass.as_ref().map(|report| report.value.into()),
        doubtful,
        estimate: line_estimate(connection),
    }
}

/// A card with everything static data says about `id`, and nothing from the
/// map yet.
fn card(id: SystemId) -> SystemCard {
    let sde = Sde::embedded();
    let mut card = SystemCard {
        id: id.0,
        name: id.to_string(),
        class: None,
        region: None,
        statics: Vec::new(),
        effect: None,
        label: None,
        notes: None,
        home: false,
        pinned: false,
        hub: false,
        import_only: false,
        can_remove: false,
        signatures: Vec::new(),
        offered_for_removal: None,
    };
    if let Some(system) = sde.system(id) {
        card.name = system.name.clone();
        card.class = system.class.map(TargetClass::short_name);
        card.region = sde.region(system.region).map(|r| r.name.clone());
        card.effect = system.effect.map(|e| effect_name(e.kind).to_owned());
        card.statics = system
            .statics
            .iter()
            .map(|code| Static {
                code: code.to_string(),
                class: sde
                    .hole_type(code)
                    .and_then(|h| h.info)
                    .and_then(|i| i.target)
                    .map(TargetClass::short_name),
            })
            .collect();
    }
    card
}

fn effect_name(kind: EffectKind) -> &'static str {
    match kind {
        EffectKind::BlackHole => "Black Hole",
        EffectKind::CataclysmicVariable => "Cataclysmic Variable",
        EffectKind::Magnetar => "Magnetar",
        EffectKind::Pulsar => "Pulsar",
        EffectKind::RedGiant => "Red Giant",
        EffectKind::WolfRayet => "Wolf-Rayet",
    }
}

#[cfg(test)]
mod tests {
    //! What the view shows of hidden chains, of removed systems and
    //! connections (ADR 0011), and of unknown systems (ADR 0009). Which chains
    //! show is tested in `core`.

    use polarized_core::{
        ActorId, Entry, EntryId, EolStage, Homes, MapDocument, MapName, Repoint, ScanGroup,
        Signature, SignatureGroup, System,
    };

    use super::*;

    const HOME: SystemId = SystemId(31000709);
    const A: SystemId = SystemId(31000007);
    const B: SystemId = SystemId(31000023);
    const C: SystemId = SystemId(30000142);
    const T: Timestamp = Timestamp(1_000);

    /// A map with HOME as its home and the chain HOME - A - B - C.
    fn chain() -> MapDocument {
        let mut doc = MapDocument::create(
            MapId([1; 16]),
            MapName::new("Home".into()).unwrap(),
            ActorId(vec![1; 16]),
        );
        for s in [HOME, A, B, C] {
            doc.put_system(&System::new(s, T)).unwrap();
        }
        doc.set_homes(&Homes::new(HOME)).unwrap();
        doc.add_connection(HOME, A, T).unwrap();
        doc.add_connection(A, B, T).unwrap();
        doc.add_connection(B, C, T).unwrap();
        doc
    }

    fn view(doc: &MapDocument, selected: Option<SystemId>) -> MapView {
        view_with(doc, selected, None, &[])
    }

    /// The view with `followed` followed and online characters in `present`.
    fn view_with(
        doc: &MapDocument,
        selected: Option<SystemId>,
        followed: Option<FollowedCharacter>,
        present: &[SystemId],
    ) -> MapView {
        let state = doc.state().unwrap();
        let presence = FromPresence {
            online: present.iter().copied().collect(),
            selected,
            followed,
            ..FromPresence::default()
        };
        build(state.meta.id, &state, &presence, &BTreeMap::new()).0
    }

    fn shown(view: &MapView) -> Vec<u32> {
        let mut ids: Vec<u32> = view.systems.iter().map(|s| s.id).collect();
        ids.sort_unstable();
        ids
    }

    fn links(view: &MapView) -> Vec<(u32, u32)> {
        view.connections.iter().map(|c| (c.a, c.b)).collect()
    }

    fn id(a: SystemId, b: SystemId) -> polarized_runtime::ConnectionId {
        polarized_runtime::ConnectionId::new(a, b).unwrap()
    }

    #[test]
    fn the_view_offers_every_class_an_unknown_system_can_be_set_to() {
        let v = view(&chain(), None);
        assert_eq!(
            v.classes,
            [
                "HS", "LS", "NS", "Pochven", "Thera", "C1", "C2", "C3", "C4", "C5", "C6", "C13",
                "C14", "C15", "C16", "C17", "C18",
            ]
        );
    }

    #[test]
    fn the_view_offers_every_size_that_can_be_set_by_hand_smallest_first() {
        let v = view(&chain(), None);
        assert_eq!(v.sizes, [Size::S, Size::M, Size::L, Size::Xl]);
    }

    #[test]
    fn removed_systems_and_connections_are_hidden() {
        let mut doc = chain();
        doc.mark_connection_removed(id(A, B), T).unwrap();
        doc.mark_system_removed(B, T).unwrap();
        doc.mark_system_removed(C, T).unwrap();
        doc.mark_connection_removed(id(B, C), T).unwrap();

        let v = view(&doc, Some(B));
        assert_eq!(shown(&v), [A.0, HOME.0]);
        assert_eq!(links(&v), [(A.0, HOME.0)]);
        assert_eq!(v.selected, None, "a removed system can't be selected");
    }

    #[test]
    fn a_connection_with_a_removed_end_is_hidden() {
        let mut doc = chain();
        // Only C is marked: its connection to B isn't, but still goes.
        doc.mark_system_removed(C, T).unwrap();

        let v = view(&doc, None);
        assert_eq!(shown(&v), [A.0, B.0, HOME.0]);
        assert_eq!(links(&v), [(A.0, B.0), (A.0, HOME.0)]);
    }

    #[test]
    fn a_hidden_chain_shows_no_cards_connections_or_unknown_systems() {
        let mut doc = chain();
        add_sig(&mut doc, B, "ABC-123", SignatureGroup::Wormhole);
        assert_eq!(unknowns(&view(&doc, None)), [(B.0, "ABC-123")]);

        doc.mark_connection_removed(id(A, B), T).unwrap();
        let v = view(&doc, Some(B));
        assert_eq!(shown(&v), [A.0, HOME.0]);
        assert_eq!(links(&v), [(A.0, HOME.0)]);
        assert!(unknowns(&v).is_empty());
        assert_eq!(v.selected, None);

        // It shows again as it was.
        let v = view_with(&doc, Some(B), None, &[C]);
        assert_eq!(shown(&v), [C.0, A.0, B.0, HOME.0]);
        assert_eq!(links(&v), [(C.0, B.0), (A.0, HOME.0)]);
        assert_eq!(unknowns(&v), [(B.0, "ABC-123")]);
        assert_eq!(v.selected, Some(B.0));
    }

    #[test]
    fn only_a_system_that_stands_alone_can_be_removed() {
        let can_remove = |doc: &MapDocument| -> Vec<u32> {
            // Without its connections, B shows only for its character.
            let v = view_with(doc, None, None, &[A, B]);
            let ids = v.systems.iter().filter(|s| s.can_remove).map(|s| s.id);
            ids.collect()
        };
        let mut doc = chain();
        assert_eq!(can_remove(&doc), [0; 0], "every system is connected");

        doc.mark_connection_removed(id(A, B), T).unwrap();
        doc.mark_connection_removed(id(B, C), T).unwrap();
        doc.mark_connection_removed(id(A, HOME), T).unwrap();
        doc.set_pinned(A, true).unwrap();
        assert_eq!(can_remove(&doc), [B.0], "not the home or the pin");

        doc.set_pinned(A, false).unwrap();
        doc.add_connection(B, C, Timestamp(2_000)).unwrap();
        doc.mark_collapsed(id(B, C), Timestamp(2_000)).unwrap();
        assert_eq!(can_remove(&doc), [A.0], "a collapsed connection counts");
    }

    #[test]
    fn a_home_always_shows_even_if_marked() {
        let mut doc = chain();
        doc.mark_system_removed(HOME, T).unwrap();

        let v = view(&doc, None);
        assert!(card_of(&v, HOME).home);
        assert_eq!(shown(&v), [HOME.0], "by itself");
    }

    // Systems with an online character in them (#607).

    /// In J-space and in K-space, and never on the map.
    const OFF_MAP: SystemId = SystemId(31001827);
    const K_OFF_MAP: SystemId = SystemId(30002187);
    const K_FAR: SystemId = SystemId(30002659);

    #[test]
    fn a_character_gives_a_j_space_system_off_the_map_a_card() {
        for system in [OFF_MAP, SystemId(31000005)] {
            let v = view_with(&chain(), Some(system), None, &[system, HOME, K_OFF_MAP]);
            assert!(shown(&v).contains(&system.0));
            assert_eq!(v.systems.len(), 5, "none for the one in K-space");
            assert_eq!(v.selected, Some(system.0));
            let card = v.systems.iter().find(|s| s.id == system.0).unwrap();
            assert!(!card.pinned && !card.home && !card.can_remove);
        }
    }

    #[test]
    fn a_character_keeps_the_card_of_a_removed_system_but_not_its_connections() {
        let mut doc = chain();
        for system in [B, C] {
            doc.put_system(&System {
                label: Some("Staging".into()),
                pinned: true,
                ..System::new(system, T)
            })
            .unwrap();
            doc.mark_system_removed(system, T).unwrap();
        }
        doc.mark_connection_removed(id(A, B), T).unwrap();
        doc.mark_connection_removed(id(B, C), T).unwrap();

        // C is in K-space.
        let v = view_with(&doc, None, None, &[B, C]);
        assert_eq!(shown(&v), [A.0, B.0, HOME.0]);
        assert_eq!(links(&v), [(A.0, HOME.0)]);
        let card = v.systems.iter().find(|s| s.id == B.0).unwrap();
        assert_eq!(card.label.as_deref(), Some("Staging"));
        assert!(!card.pinned, "the pin doesn't keep it");
        assert!(!card.can_remove, "it already is removed");
    }

    #[test]
    fn a_restored_system_shows_without_its_other_removed_connections() {
        let mut doc = chain();
        doc.mark_system_removed(B, T).unwrap();
        doc.mark_connection_removed(id(A, B), T).unwrap();
        doc.mark_connection_removed(id(B, C), T).unwrap();

        doc.add_system(B, Timestamp(2_000)).unwrap();
        doc.add_connection(A, B, Timestamp(2_000)).unwrap();

        let v = view(&doc, None);
        assert_eq!(shown(&v), [A.0, B.0, HOME.0]);
        assert_eq!(links(&v), [(A.0, B.0), (A.0, HOME.0)]);
    }

    #[test]
    fn a_signature_leads_nowhere_through_a_hidden_connection() {
        let mut doc = chain();
        for (system, sig) in [(A, "ABC-123"), (B, "DEF-456")] {
            doc.upsert_signature(&Signature {
                system_id: system,
                sig_id: SigId::parse(sig).unwrap(),
                scan_group: ScanGroup::CosmicSignature,
                group: SignatureGroup::Wormhole,
                name: None,
                signal_strength: 100.0,
                created_at: T,
                updated_at: T,
                hole_type: None,
                class: None,
                size: None,
                eol: None,
                mass: None,
            })
            .unwrap();
        }
        let claim = |sig: &str| Wormhole {
            sig_id: Some(SigId::parse(sig).unwrap()),
            hole_type: None,
        };
        doc.force_wormhole(id(A, B), A, &claim("ABC-123")).unwrap();
        doc.force_wormhole(id(B, C), B, &claim("DEF-456")).unwrap();
        let leads = |v: &MapView, system: SystemId| {
            card_of(v, system).signatures[0]
                .far_end
                .as_ref()
                .map(|f| f.system.id)
        };
        let v = view(&doc, None);
        assert_eq!(leads(&v, A), Some(B.0));
        assert_eq!(leads(&v, B), Some(C.0));

        // A removed connection, and one whose far end is removed, lead
        // nowhere, and claim nothing (#611).
        doc.mark_connection_removed(id(A, B), T).unwrap();
        doc.mark_system_removed(C, T).unwrap();
        let v = view_with(&doc, None, None, &[B]);
        assert_eq!(leads(&v, A), None);
        assert_eq!(leads(&v, B), None);
        assert_eq!(unknowns(&v).len(), 2);
    }

    #[test]
    fn a_signature_whose_connection_was_removed_can_be_led_somewhere_again() {
        // C – D, D's DEF-456 claimed for it, then both C – D and D removed
        // with a character in D (#611).
        let d = SystemId(31000200);
        let mut doc = chain();
        doc.add_system(d, T).unwrap();
        let cd = doc.add_connection(C, d, T).unwrap();
        add_sig(&mut doc, d, "DEF-456", SignatureGroup::Wormhole);
        claim(&mut doc, cd, d, "DEF-456");
        doc.mark_connection_removed(cd, Timestamp(7_000)).unwrap();
        doc.mark_system_removed(d, Timestamp(7_000)).unwrap();

        let assert_unknown = |v: &MapView| {
            let row = &card_of(v, d).signatures[0];
            assert!(row.unknown && row.can_lead_to);
            assert_eq!(unknowns(v).len(), 1);
        };
        assert_unknown(&view_with(&doc, None, None, &[d]));

        // An edit there restores it, and it has a card of its own.
        doc.add_system(d, Timestamp(8_000)).unwrap();
        assert_unknown(&view_with(&doc, None, None, &[d]));
    }

    fn add_sig(doc: &mut MapDocument, system: SystemId, sig: &str, group: SignatureGroup) {
        doc.upsert_signature(&Signature {
            system_id: system,
            sig_id: SigId::parse(sig).unwrap(),
            scan_group: ScanGroup::CosmicSignature,
            group,
            name: None,
            signal_strength: 100.0,
            created_at: T,
            updated_at: T,
            hole_type: None,
            class: None,
            size: None,
            eol: None,
            mass: None,
        })
        .unwrap();
    }

    fn claim(doc: &mut MapDocument, connection: ConnectionId, system: SystemId, sig: &str) {
        let w = Wormhole {
            sig_id: Some(SigId::parse(sig).unwrap()),
            hole_type: None,
        };
        doc.force_wormhole(connection, system, &w).unwrap();
    }

    fn unknowns(view: &MapView) -> Vec<(u32, &str)> {
        view.unknowns
            .iter()
            .map(|u| (u.system, u.sig_id.as_str()))
            .collect()
    }

    #[test]
    fn each_unclaimed_wormhole_signature_has_an_unknown_system() {
        let mut doc = chain();
        add_sig(&mut doc, A, "ABC-123", SignatureGroup::Wormhole);
        add_sig(&mut doc, A, "DEF-456", SignatureGroup::Data);
        add_sig(&mut doc, A, "GHI-789", SignatureGroup::Unknown);
        add_sig(&mut doc, B, "JKL-012", SignatureGroup::Wormhole);

        let v = view(&doc, None);
        assert_eq!(unknowns(&v), [(A.0, "ABC-123"), (B.0, "JKL-012")]);
    }

    #[test]
    fn a_claimed_signature_has_no_unknown_system() {
        let mut doc = chain();
        add_sig(&mut doc, A, "ABC-123", SignatureGroup::Wormhole);
        add_sig(&mut doc, B, "DEF-456", SignatureGroup::Wormhole);
        // Claimed on A's side of A - B.
        claim(&mut doc, id(A, B), A, "ABC-123");
        // B's DEF-456 is named only on A's side of HOME - A, not on B's.
        claim(&mut doc, id(HOME, A), A, "DEF-456");

        let v = view(&doc, None);
        assert_eq!(unknowns(&v), [(B.0, "DEF-456")]);
    }

    #[test]
    fn claims_by_collapsed_connections_count_and_by_removed_ones_dont() {
        let mut doc = chain();
        add_sig(&mut doc, A, "ABC-123", SignatureGroup::Wormhole);
        add_sig(&mut doc, B, "DEF-456", SignatureGroup::Wormhole);
        claim(&mut doc, id(HOME, A), A, "ABC-123");
        claim(&mut doc, id(B, C), B, "DEF-456");
        doc.mark_collapsed(id(HOME, A), T).unwrap();
        doc.mark_connection_removed(id(B, C), T).unwrap();

        let v = view(&doc, None);
        assert_eq!(unknowns(&v).len(), 1);
        assert!(!card_of(&v, A).signatures[0].unknown);
        assert!(card_of(&v, B).signatures[0].unknown);
    }

    #[test]
    fn a_founding_signature_has_no_unknown_system() {
        let mut doc = chain();
        add_sig(&mut doc, C, "ABC-123", SignatureGroup::Wormhole);
        let founding = SignatureKey {
            system_id: C,
            sig_id: SigId::parse("ABC-123").unwrap(),
        };
        doc.name_unknown_system(&founding, HOME, T).unwrap();

        let v = view(&doc, None);
        assert!(unknowns(&v).is_empty());

        // "Unknown" clears the claim on its removed connection (spec #100
        // §8.2): the unknown system comes back.
        doc.repoint_founding(&founding, Repoint::Unknown, T)
            .unwrap()
            .unwrap();
        assert_eq!(unknowns(&view(&doc, None)).len(), 1);
    }

    #[test]
    fn a_hidden_system_shows_no_unknown_systems() {
        let mut doc = chain();
        add_sig(&mut doc, C, "ABC-123", SignatureGroup::Wormhole);
        doc.mark_system_removed(C, T).unwrap();

        let v = view(&doc, None);
        assert!(unknowns(&v).is_empty());
    }

    #[test]
    fn removing_the_signature_removes_its_unknown_system() {
        let mut doc = chain();
        add_sig(&mut doc, A, "ABC-123", SignatureGroup::Wormhole);
        doc.remove_signature(&SignatureKey {
            system_id: A,
            sig_id: SigId::parse("ABC-123").unwrap(),
        })
        .unwrap();

        let v = view(&doc, None);
        assert!(unknowns(&v).is_empty());
    }

    fn sig_key(system: SystemId, sig: &str) -> SignatureKey {
        SignatureKey {
            system_id: system,
            sig_id: SigId::parse(sig).unwrap(),
        }
    }

    fn hole(code: &str) -> HoleType {
        HoleType::parse(code).unwrap()
    }

    const HOUR: i64 = 3_600_000;

    #[test]
    fn an_unknown_system_shows_what_was_seen_on_its_signature() {
        let mut doc = chain();
        add_sig(&mut doc, A, "ABC-123", SignatureGroup::Wormhole);
        let abc = sig_key(A, "ABC-123");
        // C247: 16 hours, to C3.
        doc.set_signature_hole(&abc, Some(&hole("C247"))).unwrap();
        doc.report_signature_mass(
            &abc,
            polarized_runtime::MassState::Reduced,
            Timestamp(5_000),
        )
        .unwrap();

        let v = view(&doc, None);
        let u = &v.unknowns[0];
        assert_eq!(u.hole_type.as_deref(), Some("C247"));
        assert_eq!(u.class.as_deref(), Some("C3"));
        assert_eq!(u.first_seen, T.into());
        assert_eq!(u.reported.eol, None);
        assert_eq!(
            u.reported.mass,
            Some(MassReport {
                mass: crate::topic::MassState::Reduced,
                at: Timestamp(5_000).into(),
            })
        );
        assert_eq!(
            u.estimate,
            Some(EstimateTimes {
                eol4h_at: Timestamp(T.0 + 12 * HOUR).into(),
                eol1h_at: Timestamp(T.0 + 15 * HOUR).into(),
                expires_at: Timestamp(T.0 + 16 * HOUR).into(),
            })
        );
    }

    #[test]
    fn an_unknown_system_with_nothing_to_go_on_has_no_class_or_estimate() {
        let mut doc = chain();
        add_sig(&mut doc, A, "ABC-123", SignatureGroup::Wormhole);
        add_sig(&mut doc, A, "DEF-456", SignatureGroup::Wormhole);
        doc.set_signature_hole(&sig_key(A, "DEF-456"), Some(&hole("K162")))
            .unwrap();

        let v = view(&doc, None);
        for u in &v.unknowns {
            assert_eq!(u.class, None, "{}", u.sig_id);
            assert_eq!(u.estimate, None, "{}", u.sig_id);
        }
        assert_eq!(v.unknowns[1].hole_type.as_deref(), Some("K162"));
    }

    #[test]
    fn a_reported_eol_gives_an_unknown_system_an_estimate() {
        let mut doc = chain();
        add_sig(&mut doc, A, "ABC-123", SignatureGroup::Wormhole);
        let abc = sig_key(A, "ABC-123");
        doc.report_signature_eol(&abc, EolStage::Eol4h, Timestamp(5_000))
            .unwrap();

        let v = view(&doc, None);
        let u = &v.unknowns[0];
        assert_eq!(
            u.reported.eol,
            Some(EolReport {
                stage: crate::topic::EolStage::Eol4h,
                at: Timestamp(5_000).into(),
                by_eve_scout: false,
            })
        );
        assert_eq!(
            u.estimate,
            Some(EstimateTimes {
                eol4h_at: Timestamp(5_000).into(),
                eol1h_at: Timestamp(5_000 + 3 * HOUR).into(),
                expires_at: Timestamp(5_000 + 4 * HOUR).into(),
            })
        );
    }

    #[test]
    fn an_unknown_system_is_hidden_from_when_its_signature_expires() {
        let mut doc = chain();
        add_sig(&mut doc, A, "ABC-123", SignatureGroup::Wormhole);
        add_sig(&mut doc, A, "DEF-456", SignatureGroup::Wormhole);
        // C247 lives 16 hours; with no type known, the longest, 48 hours.
        doc.set_signature_hole(&sig_key(A, "ABC-123"), Some(&hole("C247")))
            .unwrap();

        let v = view(&doc, None);
        let expiry: Vec<_> = v.unknowns.iter().map(|u| u.expires_at).collect();
        assert_eq!(
            expiry,
            [
                Timestamp(T.0 + 16 * HOUR).into(),
                Timestamp(T.0 + 48 * HOUR).into()
            ]
        );
    }

    #[test]
    fn an_eol_report_expires_a_signature_four_hours_later_until_the_report_changes() {
        let mut doc = chain();
        add_sig(&mut doc, A, "ABC-123", SignatureGroup::Wormhole);
        let abc = sig_key(A, "ABC-123");
        doc.report_signature_eol(&abc, EolStage::Eol4h, Timestamp(T.0 + HOUR))
            .unwrap();
        assert_eq!(
            view(&doc, None).unknowns[0].expires_at,
            Timestamp(T.0 + 5 * HOUR).into()
        );

        // A newer report replaces it, and expiry is worked out again.
        doc.report_signature_eol(&abc, EolStage::Eol4h, Timestamp(T.0 + 10 * HOUR))
            .unwrap();
        assert_eq!(
            view(&doc, None).unknowns[0].expires_at,
            Timestamp(T.0 + 14 * HOUR).into()
        );
    }

    #[test]
    fn an_eol_report_by_eve_scout_says_so() {
        let mut doc = chain();
        let entry = polarized_core::Entry {
            id: polarized_core::EntryId(7),
            hub: SystemId(31000005),
            hub_sig: SigId::parse("ABC-123").unwrap(),
            far: A,
            far_sig: SigId::parse("XYZ-789").unwrap(),
            wh_type: HoleType::parse("Q063").unwrap(),
            exits_outward: true,
            created_at: T,
            updated_at: T,
            // A scout moved it 16 h early.
            expires_at: Timestamp(T.0 + HOUR),
            lifetime: std::time::Duration::from_secs(16 * 3600),
        };
        doc.import_eve_scout(&[entry], T).unwrap();
        doc.report_eol(id(HOME, A), EolStage::Eol4h, T).unwrap();

        let v = view(&doc, None);
        let eol = |a: SystemId| {
            v.connections
                .iter()
                .find(|c| c.a == a.0 || c.b == a.0)
                .and_then(|c| c.reported.eol)
                .map(|r| r.by_eve_scout)
        };
        assert_eq!(eol(SystemId(31000005)), Some(true));
        assert_eq!(eol(HOME), Some(false), "a member's report");
    }

    #[test]
    fn an_eol_1h_report_on_a_signature_is_sent_with_its_stage_and_expires_it_an_hour_later() {
        let mut doc = chain();
        add_sig(&mut doc, A, "ABC-123", SignatureGroup::Wormhole);
        let abc = sig_key(A, "ABC-123");
        doc.report_signature_eol(&abc, EolStage::Eol1h, Timestamp(T.0 + HOUR))
            .unwrap();

        let v = view(&doc, None);
        let u = &v.unknowns[0];
        assert_eq!(
            u.reported.eol,
            Some(EolReport {
                stage: crate::topic::EolStage::Eol1h,
                at: Timestamp(T.0 + HOUR).into(),
                by_eve_scout: false,
            })
        );
        assert_eq!(u.expires_at, Timestamp(T.0 + 2 * HOUR).into());
        assert_eq!(
            u.estimate.map(|e| e.eol1h_at),
            Some(Timestamp(T.0 + HOUR).into())
        );
    }

    #[test]
    fn clearing_the_eol_report_that_expired_an_unknown_system_brings_it_back() {
        let mut doc = chain();
        add_sig(&mut doc, A, "ABC-123", SignatureGroup::Wormhole);
        let abc = sig_key(A, "ABC-123");
        // Reported an hour in, so expired from five hours in: long before
        // the 48 hours a signature of no known type lives.
        doc.report_signature_eol(&abc, EolStage::Eol4h, Timestamp(T.0 + HOUR))
            .unwrap();
        let v = view(&doc, None);
        assert_eq!(v.unknowns[0].expires_at, Timestamp(T.0 + 5 * HOUR).into());
        assert_eq!(
            sig_row(&v, A, "ABC-123").eol_reported,
            Some(EolReport {
                stage: crate::topic::EolStage::Eol4h,
                at: Timestamp(T.0 + HOUR).into(),
                by_eve_scout: false,
            })
        );

        doc.clear_signature_eol(&abc).unwrap();

        let v = view(&doc, None);
        let u = &v.unknowns[0];
        assert_eq!(u.expires_at, Timestamp(T.0 + 48 * HOUR).into());
        assert_eq!(u.reported.eol, None);
        assert_eq!(sig_row(&v, A, "ABC-123").eol_reported, None);
    }

    fn sig_row<'a>(view: &'a MapView, system: SystemId, sig: &str) -> &'a SignatureLine {
        card_of(view, system)
            .signatures
            .iter()
            .find(|l| l.sig_id == sig)
            .unwrap()
    }

    #[test]
    fn only_an_unclaimed_wormhole_signatures_row_can_expire() {
        let mut doc = chain();
        add_sig(&mut doc, A, "ABC-123", SignatureGroup::Wormhole);
        add_sig(&mut doc, A, "DEF-456", SignatureGroup::Wormhole);
        add_sig(&mut doc, A, "GHI-789", SignatureGroup::Data);
        claim(&mut doc, id(A, B), A, "DEF-456");

        let v = view(&doc, None);
        assert_eq!(
            sig_row(&v, A, "ABC-123").expires_at,
            Some(Timestamp(T.0 + 48 * HOUR).into())
        );
        // A claimed one goes with its connection, which shows its own expiry.
        assert_eq!(sig_row(&v, A, "DEF-456").expires_at, None);
        assert_eq!(sig_row(&v, A, "GHI-789").expires_at, None);
    }

    #[test]
    fn an_unclaimed_wormhole_signatures_row_has_its_unknown_systems_hole_type_and_class() {
        let mut doc = chain();
        add_sig(&mut doc, A, "ABC-123", SignatureGroup::Wormhole);
        add_sig(&mut doc, A, "DEF-456", SignatureGroup::Wormhole);
        add_sig(&mut doc, A, "GHI-789", SignatureGroup::Wormhole);
        add_sig(&mut doc, A, "JKL-012", SignatureGroup::Wormhole);
        add_sig(&mut doc, A, "MNO-345", SignatureGroup::Data);
        // H296: to C5.
        doc.set_signature_hole(&sig_key(A, "ABC-123"), Some(&hole("H296")))
            .unwrap();
        doc.set_signature_class(&sig_key(A, "DEF-456"), Some(TargetClass::Wormhole(3)))
            .unwrap();
        doc.force_wormhole(
            id(A, B),
            A,
            &Wormhole {
                sig_id: Some(SigId::parse("GHI-789").unwrap()),
                hole_type: Some(hole("N062")),
            },
        )
        .unwrap();

        let v = view(&doc, None);
        let row = |sig| {
            let l = sig_row(&v, A, sig);
            (l.hole_type.as_deref(), l.class.as_deref())
        };
        assert_eq!(row("ABC-123"), (Some("H296"), Some("C5")));
        assert_eq!(row("DEF-456"), (None, Some("C3")));
        // A claimed one shows its hole type in its far end instead.
        assert_eq!(row("GHI-789"), (None, None));
        assert_eq!(
            sig_row(&v, A, "GHI-789")
                .far_end
                .as_ref()
                .and_then(|f| f.hole_type.as_deref()),
            Some("N062")
        );
        assert_eq!(row("JKL-012"), (None, None));
        assert_eq!(row("MNO-345"), (None, None));
        // The same as its unknown system's, which its ghost card shows.
        for u in &v.unknowns {
            let l = sig_row(&v, A, &u.sig_id);
            assert_eq!(l.hole_type, u.hole_type, "{}", u.sig_id);
            assert_eq!(l.class, u.class, "{}", u.sig_id);
        }
    }

    #[test]
    fn an_expired_unclaimed_signatures_row_keeps_its_hole_type() {
        let mut doc = chain();
        add_sig(&mut doc, A, "ABC-123", SignatureGroup::Wormhole);
        let abc = sig_key(A, "ABC-123");
        doc.set_signature_hole(&abc, Some(&hole("K162"))).unwrap();
        doc.report_signature_eol(&abc, EolStage::Eol1h, T).unwrap();

        // The view doesn't depend on the clock: the UI hides the ghost
        // from expires_at on, and what is known of it stays.
        let v = view(&doc, None);
        let l = sig_row(&v, A, "ABC-123");
        assert_eq!(l.expires_at, Some(Timestamp(T.0 + HOUR).into()));
        assert_eq!(
            (l.hole_type.as_deref(), l.class.as_deref()),
            (Some("K162"), None)
        );
    }

    #[test]
    fn a_connection_reported_eol_1h_is_sent_with_its_stage_and_at_eol_1h_from_the_report() {
        let mut doc = chain();
        doc.force_wormhole(
            id(A, B),
            A,
            &Wormhole {
                sig_id: None,
                hole_type: Some(hole("C247")),
            },
        )
        .unwrap();
        doc.report_eol(id(A, B), EolStage::Eol1h, Timestamp(T.0 + 2 * HOUR))
            .unwrap();

        let v = view(&doc, None);
        let line = &lines_between(&v, A, B)[0];
        assert_eq!(
            line.reported.eol,
            Some(EolReport {
                stage: crate::topic::EolStage::Eol1h,
                at: Timestamp(T.0 + 2 * HOUR).into(),
                by_eve_scout: false,
            })
        );
        assert_eq!(
            line.estimate,
            Some(EstimateTimes {
                eol4h_at: Timestamp(T.0 - HOUR).into(),
                eol1h_at: Timestamp(T.0 + 2 * HOUR).into(),
                expires_at: Timestamp(T.0 + 3 * HOUR).into(),
            })
        );
    }

    #[test]
    fn a_connection_is_sent_with_the_times_of_both_eol_stages() {
        let mut doc = chain();
        doc.force_wormhole(
            id(A, B),
            A,
            &Wormhole {
                sig_id: None,
                hole_type: Some(hole("C247")),
            },
        )
        .unwrap();

        let v = view(&doc, None);
        // C247 lives 16 hours from T.
        assert_eq!(
            lines_between(&v, A, B)[0].estimate,
            Some(EstimateTimes {
                eol4h_at: Timestamp(T.0 + 12 * HOUR).into(),
                eol1h_at: Timestamp(T.0 + 15 * HOUR).into(),
                expires_at: Timestamp(T.0 + 16 * HOUR).into(),
            })
        );

        // Reported EOL at T + 2h: EOL 1h three hours later, gone in four.
        doc.report_eol(id(A, B), EolStage::Eol4h, Timestamp(T.0 + 2 * HOUR))
            .unwrap();
        assert_eq!(
            lines_between(&view(&doc, None), A, B)[0].estimate,
            Some(EstimateTimes {
                eol4h_at: Timestamp(T.0 + 2 * HOUR).into(),
                eol1h_at: Timestamp(T.0 + 5 * HOUR).into(),
                expires_at: Timestamp(T.0 + 6 * HOUR).into(),
            })
        );
    }

    #[test]
    fn a_connection_past_its_estimate_is_still_shown() {
        let mut doc = chain();
        doc.force_wormhole(
            id(A, B),
            A,
            &Wormhole {
                sig_id: None,
                hole_type: Some(hole("C247")),
            },
        )
        .unwrap();
        doc.report_eol(id(A, B), EolStage::Eol4h, Timestamp(T.0 - 100 * HOUR))
            .unwrap();

        let v = view(&doc, None);
        assert!(links(&v).contains(&(A.0, B.0)));
    }

    #[test]
    fn a_signature_keyed_connection_is_sent_with_its_full_id_and_comes_back_in_commands() {
        let mut doc = chain();
        let founding = polarized_core::SignatureKey {
            system_id: C,
            sig_id: SigId::parse("ABC-123").unwrap(),
        };
        let founded = polarized_runtime::ConnectionId::founded(C, HOME, founding).unwrap();
        doc.add_connection_by_id(founded, T).unwrap();

        let v = view(&doc, None);
        let line = v
            .connections
            .iter()
            .find(|c| c.id == "30000142:31000709@30000142/ABC-123")
            .expect("the signature-keyed connection is sent");
        assert_eq!((line.a, line.b), (C.0, HOME.0));

        // The ID the UI got back names the same connection in a command.
        let parsed = crate::args::connection_id(&line.id).unwrap();
        assert_eq!(parsed, founded);
        doc.report_eol(parsed, EolStage::Eol4h, Timestamp(2_000))
            .unwrap();
        assert!(doc.state().unwrap().connections[&founded].eol.is_some());
    }

    // ----- A bare connection and its only signature-keyed twin (ADR 0010) -----

    /// The chain with C's wormhole signature ABC-123 (an H296) named as
    /// leading to HOME, then the bare C-HOME added, first seen earlier.
    /// Returns the bare connection and the founded one.
    fn named_twin(doc: &mut MapDocument) -> (ConnectionId, ConnectionId) {
        add_sig(doc, C, "ABC-123", SignatureGroup::Wormhole);
        doc.set_signature_hole(&sig_key(C, "ABC-123"), Some(&hole("H296")))
            .unwrap();
        let founded = doc
            .name_unknown_system(&sig_key(C, "ABC-123"), HOME, Timestamp(5_000))
            .unwrap();
        let bare = doc.add_connection(C, HOME, Timestamp(500)).unwrap();
        (bare, founded)
    }

    fn lines_between(view: &MapView, a: SystemId, b: SystemId) -> Vec<&ConnectionLine> {
        let (low, high) = (a.0.min(b.0), a.0.max(b.0));
        view.connections
            .iter()
            .filter(|c| (c.a, c.b) == (low, high))
            .collect()
    }

    #[test]
    fn a_bare_connection_and_its_only_signature_keyed_one_show_as_one_hole() {
        let mut doc = chain();
        let (bare, founded) = named_twin(&mut doc);
        doc.report_eol(bare, EolStage::Eol4h, Timestamp(6_000))
            .unwrap();
        claim(&mut doc, bare, HOME, "XYZ-999");

        let v = view(&doc, None);
        let lines = lines_between(&v, C, HOME);
        assert_eq!(lines.len(), 1);
        let line = lines[0];
        assert_eq!(line.id, founded.to_string());
        assert_eq!(line.first_seen, Timestamp(500).into(), "the earliest");
        assert_eq!(
            line.reported.eol,
            Some(EolReport {
                stage: crate::topic::EolStage::Eol4h,
                at: Timestamp(6_000).into(),
                by_eve_scout: false,
            })
        );
        // HOME (31000709) is the high end, C (30000142) the low one.
        assert_eq!(line.a_wormhole.sig_id.as_deref(), Some("ABC-123"));
        assert_eq!(line.a_wormhole.hole_type.as_deref(), Some("H296"));
        assert_eq!(line.b_wormhole.sig_id.as_deref(), Some("XYZ-999"));
        assert!(line.estimate.is_some());
    }

    #[test]
    fn different_sigs_claimed_on_one_side_keep_the_two_holes_apart() {
        let mut doc = chain();
        let (bare, _) = named_twin(&mut doc);
        claim(&mut doc, bare, C, "DEF-456");

        assert_eq!(lines_between(&view(&doc, None), C, HOME).len(), 2);
    }

    #[test]
    fn with_two_signature_keyed_connections_the_bare_one_stays_apart() {
        let mut doc = chain();
        named_twin(&mut doc);
        add_sig(&mut doc, HOME, "GHI-789", SignatureGroup::Wormhole);
        doc.name_unknown_system(&sig_key(HOME, "GHI-789"), C, Timestamp(5_000))
            .unwrap();

        assert_eq!(lines_between(&view(&doc, None), C, HOME).len(), 3);
    }

    #[test]
    fn a_hidden_signature_keyed_connection_does_not_merge() {
        let mut doc = chain();
        let (bare, founded) = named_twin(&mut doc);
        doc.mark_connection_removed(founded, Timestamp(7_000))
            .unwrap();

        let v = view(&doc, None);
        let lines = lines_between(&v, C, HOME);
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].id, bare.to_string());
    }

    #[test]
    fn a_named_signature_leads_to_the_hole_it_shows_as() {
        let mut doc = chain();
        let (_, founded) = named_twin(&mut doc);

        let v = view(&doc, None);
        let far = card_of(&v, C).signatures[0].far_end.clone().unwrap();
        assert_eq!(far.connection_id, founded.to_string());
        assert_eq!(far.system.id, HOME.0);
        assert_eq!(far.hole_type.as_deref(), Some("H296"));
        assert!(unknowns(&v).is_empty());
    }

    // ----- Claiming a signature in the Connection panel (#107) -----

    #[test]
    fn an_end_offers_its_systems_unclaimed_wormhole_signatures() {
        let mut doc = chain();
        add_sig(&mut doc, A, "ABC-123", SignatureGroup::Wormhole);
        add_sig(&mut doc, A, "DEF-456", SignatureGroup::Data);
        add_sig(&mut doc, A, "GHI-789", SignatureGroup::Wormhole);
        claim(&mut doc, id(HOME, A), A, "GHI-789");
        // Claimed by a removed connection only: unclaimed (#611).
        add_sig(&mut doc, A, "JKL-012", SignatureGroup::Wormhole);
        doc.add_connection(A, C, T).unwrap();
        claim(&mut doc, id(A, C), A, "JKL-012");
        doc.mark_connection_removed(id(A, C), T).unwrap();
        // Unclaimed, but in a system at neither end.
        add_sig(&mut doc, C, "MNO-345", SignatureGroup::Wormhole);

        let v = view(&doc, None);
        let line = lines_between(&v, A, B)[0];
        assert_eq!(line.a, A.0);
        assert_eq!(line.a_wormhole.claimable, ["ABC-123", "JKL-012"]);
        assert!(line.b_wormhole.claimable.is_empty());
    }

    fn card_of(view: &MapView, id: SystemId) -> &SystemCard {
        view.systems.iter().find(|s| s.id == id.0).unwrap()
    }

    // EVE-Scout imports (spec #131 §12.2, §12.7).

    const THERA: SystemId = SystemId(31000005);
    const TURNUR: SystemId = SystemId(30002086);
    const D: SystemId = SystemId(30002187);

    /// Entry `id` from `hub`'s `hub_sig` to `far`'s `far_sig`.
    fn entry(id: u64, hub: SystemId, hub_sig: &str, far: SystemId, far_sig: &str) -> Entry {
        Entry {
            id: EntryId(id),
            hub,
            hub_sig: SigId::parse(hub_sig).unwrap(),
            far,
            far_sig: SigId::parse(far_sig).unwrap(),
            wh_type: hole("Q063"),
            exits_outward: true,
            created_at: T,
            updated_at: T,
            expires_at: Timestamp(100_000_000),
            lifetime: std::time::Duration::from_secs(16 * 3600),
        }
    }

    /// HOME - A as a member's chain, then Thera's entry 7 into A and its
    /// entry 8 out to D: Thera is the hub, D a dead end of it.
    fn imported() -> MapDocument {
        let mut doc = chain();
        doc.import_eve_scout(
            &[
                entry(7, THERA, "ABC-123", A, "DEF-456"),
                entry(8, THERA, "GHI-789", D, "JKL-012"),
            ],
            T,
        )
        .unwrap();
        doc
    }

    fn line_between(view: &MapView, a: SystemId, b: SystemId) -> &ConnectionLine {
        match lines_between(view, a, b)[..] {
            [line] => line,
            ref lines => panic!("{} lines between {a} and {b}", lines.len()),
        }
    }

    #[test]
    fn an_import_is_sent_with_its_eve_scout_entry_and_a_member_connection_without() {
        let v = view(&imported(), None);
        assert_eq!(
            line_between(&v, THERA, A).eve_scout_entry.as_deref(),
            Some("7")
        );
        assert_eq!(
            line_between(&v, THERA, D).eve_scout_entry.as_deref(),
            Some("8")
        );
        assert_eq!(line_between(&v, HOME, A).eve_scout_entry, None);
    }

    #[test]
    fn a_hub_is_a_system_an_import_is_founded_in() {
        let v = view(&imported(), None);
        assert!(card_of(&v, THERA).hub);
        for s in [HOME, A, D] {
            assert!(!card_of(&v, s).hub, "{s} isn't a hub");
        }
    }

    #[test]
    fn any_hub_the_feed_names_is_a_hub_and_a_hub_without_imports_is_not() {
        let mut doc = chain();
        doc.put_system(&System::new(THERA, T)).unwrap();
        doc.add_connection(C, THERA, T).unwrap();
        doc.import_eve_scout(&[entry(9, TURNUR, "ABC-123", B, "DEF-456")], T)
            .unwrap();
        let v = view(&doc, None);
        assert!(card_of(&v, TURNUR).hub);
        assert!(!card_of(&v, THERA).hub, "only a member's connection");
    }

    #[test]
    fn a_system_on_the_map_only_through_imports_is_import_only() {
        let v = view(&imported(), None);
        assert!(card_of(&v, D).import_only);
        for s in [HOME, A, B, C] {
            assert!(!card_of(&v, s).import_only, "{s} has a member's connection");
        }
        assert!(!card_of(&v, THERA).import_only, "a hub never is");
    }

    #[test]
    fn a_pinned_system_or_one_with_a_member_connection_is_not_import_only() {
        let mut doc = imported();
        doc.set_pinned(D, true).unwrap();
        assert!(!card_of(&view(&doc, None), D).import_only);

        let mut doc = imported();
        doc.add_connection(C, D, T).unwrap();
        assert!(!card_of(&view(&doc, None), D).import_only);
    }

    #[test]
    fn a_connection_without_a_source_between_a_hub_and_a_system_is_ordinary() {
        let mut doc = imported();
        // A member's own hole from Thera, as a re-point or re-add leaves it.
        doc.add_connection(THERA, C, T).unwrap();
        let v = view(&doc, None);
        assert_eq!(line_between(&v, THERA, C).eve_scout_entry, None);
        assert!(!card_of(&v, C).import_only);
    }

    // Dead ends folded into one group card per hub (spec #131 §12.3).

    const LS: SystemId = SystemId(30000012);
    const NS: SystemId = SystemId(30000208);
    const WH: SystemId = SystemId(31000880);
    const LS2: SystemId = SystemId(30005000);

    /// `imported()` plus Thera's dead ends in LS, NS and WH, and Turnur
    /// brought in by its entry into A, with one dead end in LS2.
    fn fanned() -> MapDocument {
        let mut doc = imported();
        doc.import_eve_scout(
            &[
                entry(10, THERA, "AAA-100", LS, "BBB-100"),
                entry(11, THERA, "AAA-200", NS, "BBB-200"),
                entry(12, THERA, "AAA-300", WH, "BBB-300"),
                entry(13, TURNUR, "AAA-400", A, "BBB-400"),
                entry(14, TURNUR, "AAA-500", LS2, "BBB-500"),
            ],
            T,
        )
        .unwrap();
        doc
    }

    fn group(view: &MapView, hub: SystemId) -> Option<&DeadEnds> {
        view.dead_ends.iter().find(|g| g.hub == hub.0)
    }

    #[test]
    fn each_hubs_dead_ends_form_one_group_with_a_count_per_class() {
        let v = view(&fanned(), None);
        assert_eq!(
            v.dead_ends,
            vec![
                DeadEnds {
                    hub: TURNUR.0,
                    systems: vec![LS2.0],
                    hs: 0,
                    ls: 1,
                    ns: 0,
                    wh: 0,
                },
                DeadEnds {
                    hub: THERA.0,
                    systems: vec![LS.0, NS.0, D.0, WH.0],
                    hs: 1,
                    ls: 1,
                    ns: 1,
                    wh: 1,
                },
            ]
        );
    }

    #[test]
    fn a_map_without_imports_has_no_dead_ends() {
        assert_eq!(view(&chain(), None).dead_ends, Vec::new());
    }

    #[test]
    fn two_members_importing_the_same_feed_see_the_same_groups() {
        let mut ours = chain();
        let mut theirs = MapDocument::load(ours.id(), ActorId(vec![2; 16]), &ours.save()).unwrap();
        let feed = [
            entry(7, THERA, "ABC-123", A, "DEF-456"),
            entry(8, THERA, "GHI-789", D, "JKL-012"),
            entry(10, THERA, "AAA-100", LS, "BBB-100"),
        ];
        ours.import_eve_scout(&feed, T).unwrap();
        theirs.import_eve_scout(&feed, T).unwrap();
        ours.load_incremental(&theirs.save()).unwrap();
        theirs.load_incremental(&ours.save()).unwrap();
        let groups = view(&ours, None).dead_ends;
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].systems, vec![LS.0, D.0]);
        assert_eq!(view(&theirs, None).dead_ends, groups);
    }

    #[test]
    fn the_groups_are_the_same_whatever_is_selected() {
        let doc = fanned();
        assert_eq!(view(&doc, Some(D)).dead_ends, view(&doc, None).dead_ends);
    }

    #[test]
    fn a_dead_end_with_a_second_connection_leaves_the_group() {
        let mut doc = fanned();
        doc.add_connection(C, D, T).unwrap();
        let v = view(&doc, None);
        assert!(!group(&v, THERA).unwrap().systems.contains(&D.0));
        assert_eq!(group(&v, THERA).unwrap().hs, 0);

        // A second import keeps it import-only but no dead end.
        let mut doc = fanned();
        doc.import_eve_scout(&[entry(15, TURNUR, "AAA-600", WH, "BBB-600")], T)
            .unwrap();
        let v = view(&doc, None);
        assert!(card_of(&v, WH).import_only);
        assert_eq!(group(&v, THERA).unwrap().systems, vec![LS.0, NS.0, D.0]);
        assert_eq!(group(&v, TURNUR).unwrap().systems, vec![LS2.0]);
    }

    #[test]
    fn a_dead_end_that_becomes_a_home_or_pin_leaves_the_group() {
        let mut doc = fanned();
        doc.set_pinned(D, true).unwrap();
        assert!(
            !group(&view(&doc, None), THERA)
                .unwrap()
                .systems
                .contains(&D.0)
        );

        let mut doc = fanned();
        let mut homes = Homes::new(HOME);
        homes.add(D);
        doc.set_homes(&homes).unwrap();
        assert!(
            !group(&view(&doc, None), THERA)
                .unwrap()
                .systems
                .contains(&D.0)
        );
    }

    #[test]
    fn a_hub_left_without_dead_ends_has_no_group() {
        let mut doc = fanned();
        doc.add_connection(C, LS2, T).unwrap();
        assert_eq!(group(&view(&doc, None), TURNUR), None);
    }

    #[test]
    fn an_online_character_in_a_dead_end_takes_it_out_of_the_group() {
        let v = view_with(&fanned(), None, None, &[D]);
        let thera = group(&v, THERA).unwrap();
        assert_eq!(thera.systems, vec![LS.0, NS.0, WH.0]);
        assert_eq!((thera.hs, thera.ls, thera.ns, thera.wh), (0, 1, 1, 1));
        assert!(shown(&v).contains(&D.0), "still on the view");
    }

    #[test]
    fn an_online_character_in_a_hubs_only_dead_end_leaves_it_without_a_group() {
        let v = view_with(&fanned(), None, None, &[LS2]);
        assert_eq!(group(&v, TURNUR), None);
        assert!(shown(&v).contains(&LS2.0));
    }

    #[test]
    fn with_no_online_character_left_a_dead_end_folds_back_into_its_group() {
        let doc = fanned();
        let unfolded = view_with(&doc, None, None, &[D]);
        assert!(!group(&unfolded, THERA).unwrap().systems.contains(&D.0));
        // The shell passes only online characters' systems, so one gone
        // offline leaves nothing here.
        assert_eq!(
            view_with(&doc, None, None, &[]).dead_ends,
            view(&doc, None).dead_ends
        );
        assert_eq!(
            group(&view(&doc, None), THERA).unwrap().systems,
            vec![LS.0, NS.0, D.0, WH.0]
        );
    }

    #[test]
    fn an_online_character_outside_the_dead_ends_leaves_the_groups_as_they_are() {
        let doc = fanned();
        let groups = view(&doc, None).dead_ends;
        for s in [THERA, TURNUR, HOME, A, C] {
            assert_eq!(view_with(&doc, None, None, &[s]).dead_ends, groups, "{s}");
        }
    }

    #[test]
    fn a_followed_character_in_a_dead_end_is_followed_and_its_system_selectable() {
        let followed = FollowedCharacter {
            system: D.0,
            name: "Arr Glarks".into(),
        };
        let v = view_with(&fanned(), Some(D), Some(followed.clone()), &[D]);
        assert_eq!(v.followed, Some(followed));
        assert_eq!(v.selected, Some(D.0));
        assert!(!group(&v, THERA).unwrap().systems.contains(&D.0));
    }

    // When presence has the view built again (D47 of #745).

    /// Whether the view of `doc` has to be built again when presence goes from
    /// characters in `was`, for which it was built, to characters in `is`.
    fn is_outdated(doc: &MapDocument, was: &[SystemId], is: &[SystemId]) -> bool {
        let state = doc.state().unwrap();
        let online_in = |systems: &[SystemId]| FromPresence {
            online: systems.iter().copied().collect(),
            ..FromPresence::default()
        };
        let (_, built) = build(state.meta.id, &state, &online_in(was), &BTreeMap::new());
        built.is_outdated(&state, &online_in(is))
    }

    #[test]
    fn a_character_in_a_chain_that_shows_anyway_changes_no_view() {
        let mut doc = fanned();
        doc.mark_connection_removed(id(A, B), T).unwrap();
        assert!(!is_outdated(&doc, &[], &[A]), "it logs in");
        assert!(!is_outdated(&doc, &[A], &[HOME]), "it moves");
        assert!(!is_outdated(&doc, &[A], &[]), "it leaves");
        assert!(!is_outdated(&doc, &[A], &[A, K_FAR]), "one off the map");
        // Only characters anchor B and C.
        assert!(!is_outdated(&doc, &[B], &[C]), "it moves");
        assert!(!is_outdated(&doc, &[B], &[B, C]), "another logs in");
    }

    #[test]
    fn a_chain_that_shows_or_hides_for_a_character_changes_the_view() {
        let mut doc = fanned();
        doc.mark_connection_removed(id(A, B), T).unwrap();
        assert!(is_outdated(&doc, &[], &[C]));
        assert!(is_outdated(&doc, &[B], &[HOME]));
        assert!(is_outdated(&doc, &[], &[OFF_MAP]), "a lone card");
        assert!(is_outdated(&doc, &[OFF_MAP], &[]));
    }

    /// Characters online in `online`, and `system`'s chain waiting until
    /// `until`.
    fn waiting(system: SystemId, until: i64, online: &[SystemId]) -> FromPresence {
        FromPresence {
            online: online.iter().copied().collect(),
            kept: Kept {
                waits: BTreeMap::from([(system, Timestamp(until))]),
            },
            ..FromPresence::default()
        }
    }

    #[test]
    fn a_chain_without_an_anchor_comes_with_why_it_shows() {
        let mut doc = chain();
        doc.mark_connection_removed(id(A, B), T).unwrap();
        let state = doc.state().unwrap();
        let view = |presence: &FromPresence| {
            let (view, _) = build(state.meta.id, &state, presence, &BTreeMap::new());
            (shown(&view), view.kept_chains)
        };
        let all = vec![C.0, A.0, B.0, HOME.0];
        let kept = KeptChain {
            systems: vec![C.0, B.0],
            by: KeptBy::Wait {
                hides_at: UtcMillis(5_000),
            },
        };
        assert_eq!(view(&waiting(B, 5_000, &[])), (all.clone(), vec![kept]));
        assert_eq!(view(&waiting(B, 5_000, &[C])), (all, vec![]));
        assert_eq!(view(&FromPresence::default()).1, vec![], "it is hidden");
    }

    #[test]
    fn a_chain_that_shows_for_another_reason_changes_the_view() {
        let mut doc = fanned();
        doc.mark_connection_removed(id(A, B), T).unwrap();
        let state = doc.state().unwrap();
        let (_, built) = build(
            state.meta.id,
            &state,
            &waiting(B, 5_000, &[]),
            &BTreeMap::new(),
        );
        assert!(!built.is_outdated(&state, &waiting(B, 5_000, &[A])));
        assert!(built.is_outdated(&state, &waiting(B, 5_000, &[C])));
        assert!(built.is_outdated(&state, &waiting(B, 6_000, &[])));
        assert!(built.is_outdated(&state, &FromPresence::default()));
    }

    #[test]
    fn a_character_that_enters_or_leaves_a_dead_end_changes_the_view() {
        let doc = fanned();
        assert!(is_outdated(&doc, &[HOME], &[D]));
        assert!(is_outdated(&doc, &[D], &[HOME]));
        assert!(is_outdated(&doc, &[D], &[LS]));
        assert!(!is_outdated(&doc, &[D], &[D, A]));
    }

    #[test]
    fn the_followed_character_and_the_selection_change_the_view_where_it_shows_them() {
        let state = chain().state().unwrap();
        let following = |system: SystemId| FromPresence {
            online: BTreeSet::from([system]),
            selected: Some(system),
            followed: Some(FollowedCharacter {
                system: system.0,
                name: "Arr Glarks".into(),
            }),
            ..FromPresence::default()
        };
        let (_, built) = build(state.meta.id, &state, &following(A), &BTreeMap::new());
        assert!(!built.is_outdated(&state, &following(A)));
        assert!(built.is_outdated(&state, &following(B)));

        // In K-space off the map, neither shows.
        let (_, built) = build(
            state.meta.id,
            &state,
            &following(K_OFF_MAP),
            &BTreeMap::new(),
        );
        assert!(!built.is_outdated(&state, &following(K_FAR)));
    }

    /// A made-up map of `count` systems in ten chains, each with a home, and
    /// eight signatures per system: three wormholes, of which the
    /// connections claim up to two.
    fn big_map(count: u32) -> MapState {
        let mut state = chain().state().unwrap();
        let connection = state.connections.values().next().unwrap().clone();
        state.systems.clear();
        state.connections.clear();
        let sig_id = |n: u32| SigId::parse(&format!("ABC-{n:03}")).unwrap();
        let ids: Vec<SystemId> = (1..=count).map(|n| SystemId(31_000_000 + n)).collect();
        state.homes = Some(Homes::try_from(ids[..10].to_vec()).unwrap());
        for (i, &system) in ids.iter().enumerate() {
            state.systems.insert(system, System::new(system, T));
            for n in 0..8 {
                let sig = Signature {
                    system_id: system,
                    sig_id: sig_id(n),
                    scan_group: ScanGroup::CosmicSignature,
                    group: if n < 3 {
                        SignatureGroup::Wormhole
                    } else {
                        SignatureGroup::Gas
                    },
                    name: None,
                    signal_strength: 100.0,
                    created_at: T,
                    updated_at: T,
                    hole_type: None,
                    class: None,
                    size: None,
                    eol: None,
                    mass: None,
                };
                state.signatures.insert(sig.key(), sig);
            }
            // The first ten start the chains, and each other system hangs on
            // one 10, 20 or 30 before it.
            let Some(nearest) = i.checked_sub(10) else {
                continue;
            };
            let from = ids[nearest.checked_sub(10 * (i % 3)).unwrap_or(nearest)];
            let claims = |n| Wormhole {
                sig_id: Some(sig_id(n)),
                hole_type: None,
            };
            let connection = Connection {
                id: id(from, system),
                low_wormhole: claims(1),
                high_wormhole: claims(0),
                ..connection.clone()
            };
            state.connections.insert(connection.id, connection);
        }
        state
    }

    /// Only prints, for a PR that touches building the view to quote before
    /// and after (#743):
    ///
    /// ```sh
    /// CARGO_PROFILE_DEV_OPT_LEVEL=3 CARGO_PROFILE_TEST_OPT_LEVEL=3 \
    ///   cargo test -p polarized-app --lib time_the_view -- --ignored --nocapture
    /// ```
    #[test]
    #[ignore = "only prints how long building the view takes"]
    fn time_the_view() {
        for count in [100, 200, 300, 500] {
            let state = big_map(count);
            let mut times: Vec<_> = (0..5)
                .map(|_| {
                    let start = std::time::Instant::now();
                    let offers = BTreeMap::new();
                    let presence = FromPresence::default();
                    let built = build(state.meta.id, &state, &presence, &offers);
                    std::hint::black_box(built);
                    start.elapsed()
                })
                .collect();
            times.sort_unstable();
            println!("{count} systems: {} ms", times[2].as_millis());
        }
    }
}
