//! Builds the `active_map_view` topic from a map's state, resolving what each
//! card shows through static data (`polarized-sde`).

use std::collections::BTreeMap;
use std::time::Duration;

use polarized_runtime::{
    Connection, HoleType, HoleTypes, MapId, MapState, SigId, SystemId, Timestamp, Wormhole,
};
use polarized_sde::{EffectKind, Sde};

use crate::error::{CommandError, ErrorKind};
use crate::topic::{
    ConnectionLine, EstimateTimes, HoleTypeDetails, Kilograms, MapView, MassReport, Reported,
    SignatureLine, Static, SystemCard, SystemHit, WormholeLine,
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

fn connection_line(c: &Connection, eol_threshold: Duration) -> ConnectionLine {
    let (low, high) = (c.id.low(), c.id.high());
    // The estimate's times don't depend on the time it is asked at, only
    // its status does, and the UI works the status out as it counts down.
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
        a_wormhole: wormhole_line(low, &c.low_wormhole, high, &c.high_wormhole),
        b_wormhole: wormhole_line(high, &c.high_wormhole, low, &c.low_wormhole),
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

/// The wormhole `w` in `system`, whose other end is `far_w` in `far`.
fn wormhole_line(system: SystemId, w: &Wormhole, far: SystemId, far_w: &Wormhole) -> WormholeLine {
    let sde = Sde::embedded();
    let details = w.hole_type.as_ref().and_then(|t| match sde.lookup(t) {
        Some(info) => Some(details(info, info.target)),
        // A K162 is the far end of the other end's type: same lifetime and
        // mass, leading to the other end's system.
        None if is_k162(t) => far_w
            .hole_type
            .as_ref()
            .filter(|t| !is_k162(t))
            .and_then(|t| sde.lookup(t))
            .map(|info| details(info, sde.system(far).and_then(|s| s.class))),
        None => None,
    });
    WormholeLine {
        system: system.0,
        sig_id: w.sig_id.as_ref().map(SigId::to_string),
        hole_type: w.hole_type.as_ref().map(HoleType::to_string),
        details,
    }
}

fn is_k162(t: &HoleType) -> bool {
    t.as_str() == "K162"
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

/// `id` as a system ID, if static data knows the system.
pub(crate) fn known_system(id: u32) -> Result<SystemId, CommandError> {
    let id = SystemId(id);
    match Sde::embedded().system(id) {
        Some(_) => Ok(id),
        None => Err(CommandError::new(
            ErrorKind::InvalidArgument,
            format!("there is no solar system with ID {id}"),
        )),
    }
}

/// `text` as a hole type static data knows, such as `H296` or `K162`.
pub(crate) fn known_hole_type(text: &str) -> Result<HoleType, CommandError> {
    let invalid = |e: &dyn std::fmt::Display| CommandError::new(ErrorKind::InvalidArgument, e);
    let hole_type = HoleType::parse(text).map_err(|e| invalid(&e))?;
    match Sde::embedded().hole_type(&hole_type) {
        Some(_) => Ok(hole_type),
        None => Err(invalid(&format!("there is no wormhole type {hole_type}"))),
    }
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
