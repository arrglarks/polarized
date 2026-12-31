//! Which **chains** a map has, and which of them show on one member's view.
//!
//! Two questions are kept apart. Whether something is **on the map** is up to
//! the marks alone (ADR 0011): it is in the map and not removed, and for a
//! connection neither are its ends ([`is_on_map`]). That is the same for every
//! member. Whether it is **showing** is up to who is online too, so it can
//! differ between members. [`chains`] is the one place that decides it: whoever
//! asks what a member sees asks there.
//!
//! A chain shows while something **anchors** it: a home, a pinned system or an
//! online character. Any other is **hidden**. It stays on the map unchanged,
//! and nothing is written when a chain is hidden or comes back. On one member's
//! own view something else can keep such a chain a while longer
//! ([`Chains::with_kept`]). That decides nothing but what the member sees.

use std::collections::{BTreeMap, BTreeSet};

use crate::cascade::is_on_map;
use crate::connection::ConnectionId;
use crate::document::MapState;
use crate::system::SystemId;
use crate::time::Timestamp;
use crate::wormhole::{Space, classify};

/// A connected set of systems, joined by connections on the map in any state,
/// collapsed and expired ones too. A system without one is a chain of its own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chain {
    pub systems: BTreeSet<SystemId>,
    /// Everything it shows for. Each is enough by itself; without any, it is
    /// hidden.
    pub reasons: BTreeSet<Reason>,
}

impl Chain {
    pub fn is_showing(&self) -> bool {
        !self.reasons.is_empty()
    }

    /// Whether anything anchors it, which is the same for every member who
    /// knows of the same online characters.
    pub fn is_anchored(&self) -> bool {
        self.reasons.iter().any(|reason| reason.is_anchor())
    }

    /// Whether a home or a pin anchors it, so that it shows whoever is online.
    pub fn has_home_or_pin(&self) -> bool {
        self.reasons.contains(&Reason::Home) || self.reasons.contains(&Reason::Pin)
    }
}

/// Why a [`Chain`] shows: its anchors or, only if it has none, what keeps it
/// on this member's view. Of the latter the first in this order is the one to
/// name (D11 of #745).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Reason {
    /// One of its systems is a home, removed or not.
    Home,
    /// One of its systems has a pin. A removed system's counts for nothing.
    Pin,
    /// An online character is in one of its systems. One in K-space counts
    /// only if the chain has other systems.
    Character,
    /// The member has a panel open in it. It hides once that is closed.
    Panel,
    /// The route that the member picked goes through it, and is shown.
    Route,
    /// Its last anchor was an online character, which left not long ago. It
    /// hides at `until`.
    Wait { until: Timestamp },
}

impl Reason {
    fn is_anchor(self) -> bool {
        match self {
            Self::Home | Self::Pin | Self::Character => true,
            Self::Panel | Self::Route | Self::Wait { .. } => false,
        }
    }
}

/// What keeps chains without an anchor on one member's view (D7 to D9 of
/// #745). It is never written, and decides nothing that is.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Kept {
    /// The panel the member has open.
    pub panel: Option<OpenPanel>,
    /// The systems whose chains the picked route goes through, while it is
    /// shown ([`Route::goes_through`](crate::Route::goes_through)). One
    /// without connections isn't kept, as the member has none to check there.
    pub route: BTreeSet<SystemId>,
    /// The systems that a chain's last online character left, and until when
    /// each keeps its chain.
    pub waits: BTreeMap<SystemId, Timestamp>,
}

/// A panel that is open in the map, and keeps its chain until it is closed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpenPanel {
    System(SystemId),
    /// It keeps the chain of both ends while the connection is on the map.
    /// Once that is removed it keeps nothing.
    Connection(ConnectionId),
}

/// A map's chains, as [`chains`] works them out. None by default.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Chains {
    /// By lowest system ID.
    chains: Vec<Chain>,
    /// Where in `chains` each system is.
    places: BTreeMap<SystemId, usize>,
    /// The J-space systems with an online character in them.
    occupied: BTreeSet<SystemId>,
}

impl Chains {
    /// These chains of `map`, which show for their anchors alone, with what
    /// `kept` keeps on this member's view as well. It says nothing of a chain
    /// that has an anchor, or of a system that isn't on the map.
    pub fn with_kept(mut self, map: &MapState, kept: &Kept) -> Self {
        let open = match kept.panel {
            Some(OpenPanel::System(system)) => Some(system),
            // Its other end is in the same chain.
            Some(OpenPanel::Connection(id)) => (map.connections.get(&id))
                .filter(|c| is_on_map(map, c))
                .map(|c| c.id.low()),
            None => None,
        };
        if let Some(system) = open {
            self.keep(system, Reason::Panel);
        }
        for &system in &kept.route {
            if self.of(system).is_some_and(|c| c.systems.len() > 1) {
                self.keep(system, Reason::Route);
            }
        }
        let mut waits: BTreeMap<usize, (SystemId, Timestamp)> = BTreeMap::new();
        for (&system, &until) in &kept.waits {
            if let Some(&place) = self.places.get(&system) {
                let last = waits.entry(place).or_insert((system, until));
                last.1 = until.max(last.1);
            }
        }
        for (system, until) in waits.into_values() {
            self.keep(system, Reason::Wait { until });
        }
        self
    }

    /// Has the chain of `system` show for `reason`, unless it has an anchor.
    fn keep(&mut self, system: SystemId, reason: Reason) {
        if let Some(&place) = self.places.get(&system) {
            let chain = &mut self.chains[place];
            if !chain.is_anchored() {
                chain.reasons.insert(reason);
            }
        }
    }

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

    /// The systems that the edit between `before` and these chains hid (D24 of
    /// #745), if both were worked out for the same characters: those that lost
    /// their last anchor, whatever else keeps them on this member's view, and
    /// those that left that view.
    pub fn hidden_since(&self, before: &Self) -> BTreeSet<SystemId> {
        let lost = |system: &SystemId, was: &Chain| {
            let is = self.of(*system);
            let anchored = is.is_some_and(Chain::is_anchored);
            let showing = is.is_some_and(Chain::is_showing);
            (was.is_anchored() && !anchored) || (was.is_showing() && !showing)
        };
        (before.places.iter())
            .filter(|(system, place)| lost(system, &before.chains[**place]))
            .map(|(system, _)| *system)
            .collect()
    }

    /// Whether an open panel keeps every one of `systems` showing, so that they
    /// hide once it is closed.
    pub fn panel_keeps(&self, systems: &BTreeSet<SystemId>) -> bool {
        let keeps = |chain: &Chain| chain.reasons.contains(&Reason::Panel);
        systems.iter().all(|s| self.of(*s).is_some_and(keeps))
    }

    /// Whether an online character in `system` keeps it showing whatever the
    /// map says of it (#607). It may not be on the map then, or be taken off
    /// it at any time, so an edit in it adds or restores it.
    pub fn is_kept_by_character(&self, system: SystemId) -> bool {
        self.occupied.contains(&system)
    }
}

/// Every chain of `map`, and what anchors it on the view of a member who
/// knows of online characters in the systems `online`. Whose characters those
/// are, and where one with a held jump is, is for the caller to say.
///
/// Members don't all know of the same characters, so what an edit writes must
/// not depend on the answer. The one exception is whether it also adds the
/// system it is made in ([`Chains::is_kept_by_character`]).
///
/// A home, a pin and an online character each anchor their whole chain. What
/// differs for a system by itself:
///
/// - A home shows even if it is removed. A signed home that hasn't reached the
///   document yet isn't on the map, so it doesn't count.
/// - A pin on a removed system counts for nothing.
/// - A character shows its system only in J-space, Thera included, and there
///   even if it is removed or was never on the map (#607). In K-space it needs
///   a connection.
pub fn chains(map: &MapState, online: &BTreeSet<SystemId>) -> Chains {
    let in_j_space = |s: &SystemId| matches!(classify(*s), Space::JSpace | Space::Thera);
    let occupied: BTreeSet<SystemId> = online.iter().copied().filter(in_j_space).collect();
    let on_map = |s: SystemId| map.systems.get(&s).is_some_and(|s| s.removed_at.is_none());

    let kept = (map.systems.keys().copied()).filter(|s| on_map(*s) || map.is_home(*s));
    let mut neighbours: BTreeMap<SystemId, Vec<SystemId>> = kept
        .chain(occupied.iter().copied())
        .map(|system| (system, Vec::new()))
        .collect();
    for c in map.connections.values() {
        let (low, high) = (c.id.low(), c.id.high());
        let has_both = neighbours.contains_key(&low) && neighbours.contains_key(&high);
        if has_both && is_on_map(map, c) {
            neighbours.entry(low).or_default().push(high);
            neighbours.entry(high).or_default().push(low);
        }
    }
    let reasons_at = |system: SystemId, is_alone: bool| {
        let has_character = if is_alone {
            occupied.contains(&system)
        } else {
            online.contains(&system)
        };
        [
            (Reason::Home, map.is_home(system)),
            (Reason::Pin, on_map(system) && map.systems[&system].pinned),
            (Reason::Character, has_character),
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
        let is_alone = systems.len() == 1;
        let reasons = (systems.iter())
            .flat_map(|s| reasons_at(*s, is_alone))
            .collect();
        chains.push(Chain { systems, reasons });
    }
    Chains {
        chains,
        places,
        occupied,
    }
}

/// The systems of `map` that are in a chain with an anchor, given the systems
/// `online` with an online character in them. It is what an import goes by
/// (D38 of #745): a second, narrower question than [`chains`], as whatever
/// else keeps a chain on one member's view doesn't count.
///
/// The caller leaves out of `online` whoever hides its location from the map,
/// so that no import gives it away.
pub fn anchored(map: &MapState, online: &BTreeSet<SystemId>) -> BTreeSet<SystemId> {
    chains(map, online).showing().collect()
}
