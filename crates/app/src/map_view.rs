//! Builds the `active_map_view` topic from a map's state, resolving what each
//! card shows through static data (`polarized-sde`).

use std::collections::BTreeMap;
use std::time::Duration;

use polarized_runtime::{
    Connection, HoleType, HoleTypes, MapId, MapState, SigId, SystemId, Timestamp, Wormhole,
};
use polarized_sde::{EffectKind, Sde};

use crate::topic::{
    ConnectionLine, EstimateTimes, FarEnd, FarSystem, HoleTypeDetails, Kilograms, MapView,
    MassReport, Reported, SignatureLine, Static, SystemCard, SystemHit, WormholeLine,
};

/// How many systems a search returns at most.
const SEARCH_LIMIT: usize = 20;

/// The view of the map `map_id` in `state`, with `selected` as the selected
/// system (if it is shown), `offers` as the sig IDs offered for removal
/// in each system, and estimates using `eol_threshold`.
pub(crate) fn build(
    map_id: MapId,
    state: &MapState,
    selected: Option<SystemId>,
    offers: &BTreeMap<SystemId, Vec<SigId>>,
    eol_threshold: Duration,
) -> MapView {
    let homes: Vec<SystemId> = state
        .homes
        .as_ref()
        .map(|h| h.as_slice().to_vec())
        .unwrap_or_default();
    let connected = |id: SystemId| {
        state
            .connections
            .keys()
            .any(|c| c.low() == id || c.high() == id)
    };
    let systems = state
        .systems
        .values()
        .filter(|s| s.pinned || homes.contains(&s.id) || connected(s.id))
        .map(|s| {
            let mut card = card(s.id);
            card.label = s.label.clone();
            card.notes = s.notes.clone();
            card.home = homes.contains(&s.id);
            card.pinned = s.pinned;
            card.signatures = state
                .signatures
                .values()
                .filter(|sig| sig.system_id == s.id)
                .map(|sig| SignatureLine {
                    sig_id: sig.sig_id.to_string(),
                    scan_group: sig.scan_group.into(),
                    group: sig.group.into(),
                    name: sig.name.clone(),
                    signal: sig.signal_strength,
                    far_end: far_end(state, &homes, s.id, &sig.sig_id),
                })
                .collect();
            card.offered_for_removal = offers
                .get(&s.id)
                .map(|ids| ids.iter().map(SigId::to_string).collect())
                .unwrap_or_default();
            card
        })
        .collect::<Vec<_>>();
    let selected = selected
        .filter(|id| systems.iter().any(|s| s.id == id.0))
        .map(|id| id.0);
    let connections = state
        .connections
        .values()
        .map(|c| connection_line(c, eol_threshold))
        .collect();
    MapView {
        map_id: map_id.into(),
        name: state.meta.name.to_string(),
        homes: homes.iter().map(|h| h.0).collect(),
        systems,
        connections,
        selected,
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
    let c = state.connections.values().find(|c| {
        c.wormhole_in(system)
            .is_some_and(|w| w.sig_id.as_ref() == Some(sig_id))
    })?;
    let far = if c.id.low() == system {
        c.id.high()
    } else {
        c.id.low()
    };
    let near_wormhole = c.wormhole_in(system)?;
    let far_wormhole = c.wormhole_in(far)?;
    let card = card(far);
    Some(FarEnd {
        connection_id: c.id.to_string(),
        hole_type: near_wormhole.hole_type.as_ref().map(HoleType::to_string),
        system: FarSystem {
            id: far.0,
            name: card.name,
            class: card.class,
            label: state.systems.get(&far).and_then(|s| s.label.clone()),
            home: homes.contains(&far),
        },
        collapsed: c.collapsed.is_some(),
        far_sig_id: far_wormhole.sig_id.as_ref().map(SigId::to_string),
    })
}

fn connection_line(c: &Connection, eol_threshold: Duration) -> ConnectionLine {
    let (low, high) = (c.id.low(), c.id.high());
    // The estimate's times don't depend on the time it is made for, only
    // its status does. The view carries just the times, so it never goes
    // stale; the UI works the status out from them on its 1 s tick.
    let estimate = polarized_runtime::estimate(c, Sde::embedded(), eol_threshold, Timestamp(0))
        .map(|e| EstimateTimes {
            eol_at: e.eol_at.into(),
            expires_at: e.expires_at.into(),
        });
    ConnectionLine {
        id: c.id.to_string(),
        a: low.0,
        b: high.0,
        collapsed: c.collapsed.is_some(),
        a_wormhole: wormhole_line(c, low, &c.low_wormhole, high),
        b_wormhole: wormhole_line(c, high, &c.high_wormhole, low),
        first_seen: c.first_seen.into(),
        reported: Reported {
            eol: c.eol.as_ref().map(|r| r.at.into()),
            mass: c.mass.as_ref().map(|r| MassReport {
                mass: r.value.into(),
                at: r.at.into(),
            }),
            collapsed: c.collapsed.as_ref().map(|r| r.at.into()),
        },
        estimate,
    }
}

/// The wormhole `w` of connection `c` in `system`, whose other end is in
/// `far`.
fn wormhole_line(c: &Connection, system: SystemId, w: &Wormhole, far: SystemId) -> WormholeLine {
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
        details,
    }
}

fn details(
    info: polarized_runtime::HoleTypeInfo,
    leads_to: Option<polarized_runtime::TargetClass>,
) -> HoleTypeDetails {
    HoleTypeDetails {
        lifetime_minutes: u32::try_from(info.lifetime.as_secs() / 60).unwrap_or(u32::MAX),
        max_mass_kg: Kilograms(info.max_mass_kg),
        max_jump_mass_kg: Kilograms(info.max_jump_mass_kg),
        leads_to: leads_to.map(class_name),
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
        .map(|s| {
            let card = card(s.id);
            SystemHit {
                id: card.id,
                name: card.name,
                class: card.class,
                region: card.region,
            }
        })
        .collect()
}

/// The name of `id`, or the ID itself when static data doesn't know it.
pub(crate) fn system_name(id: SystemId) -> String {
    Sde::embedded()
        .system(id)
        .map_or_else(|| id.to_string(), |s| s.name.clone())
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
        signatures: Vec::new(),
        offered_for_removal: Vec::new(),
    };
    if let Some(system) = sde.system(id) {
        card.name = system.name.clone();
        card.class = system.class.map(class_name);
        card.region = sde.region(system.region).map(|r| r.name.clone());
        card.effect = system.effect.map(|e| effect_name(e.kind).to_owned());
        card.statics = system
            .statics
            .iter()
            .map(|code| Static {
                code: code.to_string(),
                leads_to: sde
                    .hole_type(code)
                    .and_then(|h| h.info)
                    .and_then(|i| i.target)
                    .map(class_name),
            })
            .collect();
    }
    card
}

fn class_name(class: polarized_runtime::TargetClass) -> String {
    use polarized_runtime::TargetClass::*;
    match class {
        HighSec => "HS".into(),
        LowSec => "LS".into(),
        NullSec => "NS".into(),
        Pochven => "Pochven".into(),
        Thera => "Thera".into(),
        Wormhole(n) => format!("C{n}"),
    }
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
