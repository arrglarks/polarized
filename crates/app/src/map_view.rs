//! Builds the `active_map_view` topic from a map's state, resolving what each
//! card shows through static data (`polarized-sde`).

use std::collections::BTreeMap;

use polarized_runtime::{MapId, MapState, SigId, SystemId};
use polarized_sde::{EffectKind, Sde};

use crate::error::{CommandError, ErrorKind};
use crate::topic::{ConnectionLine, MapView, SignatureLine, Static, SystemCard, SystemHit};

/// How many systems a search returns at most.
const SEARCH_LIMIT: usize = 20;

/// The view of the map `map_id` in `state`, with `selected` as the selected
/// system (if it is shown) and `offers` as the sig IDs offered for removal
/// in each system.
pub(crate) fn build(
    map_id: MapId,
    state: &MapState,
    selected: Option<SystemId>,
    offers: &BTreeMap<SystemId, Vec<SigId>>,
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
        .map(|c| ConnectionLine {
            id: c.id.to_string(),
            a: c.id.low().0,
            b: c.id.high().0,
            collapsed: c.collapsed.is_some(),
        })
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
