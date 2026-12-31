//! Which **chains** a map has, and which of them show on one member's view.
//!
//! Two questions are kept apart. Whether something is **on the map** is up to
//! the marks alone (ADR 0011): it is in the map and not removed, and for a
//! connection neither are its ends ([`is_on_map`]). That is the same for every
//! member. Whether it is **showing** is up to who is online too, so it can
//! differ between members. [`chains`] is the one place that decides it: whoever
//! asks what a member sees asks there.

use std::collections::{BTreeMap, BTreeSet};

use crate::cascade::is_on_map;
use crate::document::MapState;
use crate::system::SystemId;
use crate::wormhole::{Space, classify};

/// A connected set of systems, joined by connections on the map in any state.
/// A system without one is a chain of its own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chain {
    pub systems: BTreeSet<SystemId>,
    /// Everything it shows for. Each is enough by itself; without any, it
    /// doesn't show.
    pub reasons: BTreeSet<Reason>,
}

impl Chain {
    pub fn is_showing(&self) -> bool {
        !self.reasons.is_empty()
    }
}

/// Why a [`Chain`] shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Reason {
    /// One of its systems is a home, removed or not.
    Home,
    /// One of its systems has a pin. A removed system's counts for nothing.
    Pin,
    /// An online character is in one of its J-space systems, Thera included.
    Character,
    /// One of its systems has a connection, or had one that is removed by now
    /// (then it is an island).
    Connection,
}

/// A map's chains, as [`chains`] works them out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chains {
    /// By lowest system ID.
    chains: Vec<Chain>,
    /// Where in `chains` each system is.
    places: BTreeMap<SystemId, usize>,
    /// The J-space systems with an online character in them.
    occupied: BTreeSet<SystemId>,
}

impl Chains {
    /// Every chain, whether it shows or not, ordered by lowest system ID.
    pub fn iter(&self) -> impl Iterator<Item = &Chain> {
        self.chains.iter()
    }

    /// The chain that `system` is in. `None` for one that isn't on the map,
    /// unless it shows all the same.
    pub fn of(&self, system: SystemId) -> Option<&Chain> {
        self.places.get(&system).map(|&place| &self.chains[place])
    }

    /// Whether `system` is showing.
    pub fn is_showing(&self, system: SystemId) -> bool {
        self.of(system).is_some_and(Chain::is_showing)
    }

    /// The systems showing, ordered by ID.
    pub fn showing(&self) -> impl Iterator<Item = SystemId> {
        let showing = |(_, place): &(_, &usize)| self.chains[**place].is_showing();
        self.places
            .iter()
            .filter(showing)
            .map(|(system, _)| *system)
    }

    /// Whether an online character in `system` keeps it showing whatever the
    /// map says of it (#607). It may not be on the map then, or be taken off
    /// it at any time, so an edit in it adds or restores it.
    pub fn is_kept_by_character(&self, system: SystemId) -> bool {
        self.occupied.contains(&system)
    }
}

/// Every chain of `map`, and what it shows for on the view of a member who
/// knows of online characters in the systems `online`. Whose characters those
/// are, and where one with a held jump is, is for the caller to say.
///
/// Members don't all know of the same characters, so what an edit writes must
/// not depend on the answer. The one exception is whether it also adds the
/// system it is made in ([`Chains::is_kept_by_character`]).
///
/// Every chain of two or more systems shows, and one system alone shows:
///
/// - if it is a home, even a removed one. A signed home that hasn't reached
///   the document yet isn't on the map, so it doesn't count.
/// - if it is on the map with a pin;
/// - as an island, if it is on the map and has only removed connections, or
///   connections to removed systems;
/// - if it is in J-space, Thera included, with an online character in it, even
///   if it is removed or was never on the map (#607).
pub fn chains(map: &MapState, online: &BTreeSet<SystemId>) -> Chains {
    let in_j_space = |s: &SystemId| matches!(classify(*s), Space::JSpace | Space::Thera);
    let occupied: BTreeSet<SystemId> = online.iter().copied().filter(in_j_space).collect();
    let on_map = |s: SystemId| map.systems.get(&s).is_some_and(|s| s.removed_at.is_none());

    let kept = (map.systems.keys().copied()).filter(|s| on_map(*s) || map.is_home(*s));
    let mut neighbours: BTreeMap<SystemId, Vec<SystemId>> = kept
        .chain(occupied.iter().copied())
        .map(|system| (system, Vec::new()))
        .collect();
    let mut ever_connected = BTreeSet::new();
    for c in map.connections.values() {
        let (low, high) = (c.id.low(), c.id.high());
        ever_connected.extend([low, high]);
        let has_both = neighbours.contains_key(&low) && neighbours.contains_key(&high);
        if has_both && is_on_map(map, c) {
            neighbours.entry(low).or_default().push(high);
            neighbours.entry(high).or_default().push(low);
        }
    }
    let reasons_at = |system: SystemId| {
        [
            (Reason::Home, map.is_home(system)),
            (Reason::Pin, on_map(system) && map.systems[&system].pinned),
            (Reason::Character, occupied.contains(&system)),
            (
                Reason::Connection,
                on_map(system) && ever_connected.contains(&system),
            ),
        ]
        .into_iter()
        .filter_map(|(reason, holds)| holds.then_some(reason))
    };

    let mut chains: Vec<Chain> = Vec::new();
    let mut places = BTreeMap::new();
    for &first in neighbours.keys() {
        if places.contains_key(&first) {
            continue;
        }
        let place = chains.len();
        places.insert(first, place);
        let mut systems = BTreeSet::from([first]);
        let mut ahead = vec![first];
        while let Some(system) = ahead.pop() {
            for &next in &neighbours[&system] {
                if systems.insert(next) {
                    places.insert(next, place);
                    ahead.push(next);
                }
            }
        }
        let reasons = systems.iter().flat_map(|s| reasons_at(*s)).collect();
        chains.push(Chain { systems, reasons });
    }
    Chains {
        chains,
        places,
        occupied,
    }
}
