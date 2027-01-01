//! The five minutes that a chain stays on the view after its last online
//! character left it (D7 of #745), so that a relog doesn't make it vanish.
//!
//! The waits are this installation's own: they are in memory only, and decide
//! nothing that is written. Each hangs on the system a character left from.
//! They run on in every map, whichever is active.
//!
//! What starts and ends them is that something changed which characters are
//! where, or what is on a map. So whoever changes either says what happened
//! with [`Shared::anchors_changed`] instead of [`Shared::changed`]. Time ends
//! them too: see [`Shell::end_waits_at`].

use super::*;

use polarized_runtime::OnionAddr;

/// How long a chain stays after its last online character left it.
const WAIT_MILLIS: i64 = 5 * 60 * 1000;

/// How often [`Shell::start_ending_waits`] looks for waits that are over.
const TICK: Duration = Duration::from_secs(1);

/// Where an online character that counts for a map is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Stay {
    pub(super) system: SystemId,
    /// It came from another chain with a jump that is held, so it may not be
    /// here. Something else anchors this chain too: without that, it would
    /// count in the system it left.
    pub(super) is_unsure: bool,
    /// The member that reported it; `None` for one of ours.
    pub(super) peer: Option<OnionAddr>,
}

/// What the waits of all maps need to remember.
#[derive(Debug, Default)]
pub(super) struct Waits {
    /// The time now, as last looked at. `None` until then.
    now: Option<Timestamp>,
    maps: BTreeMap<MapId, MapWaits>,
}

#[derive(Debug, Default)]
struct MapWaits {
    /// Where the map's online characters were last, by character ID.
    stays: BTreeMap<u64, Stay>,
    /// Until when each system that a character left keeps its chain.
    until: BTreeMap<SystemId, Timestamp>,
}

impl Waits {
    /// Until when which systems of `map` keep their chains.
    pub(super) fn of(&self, map: MapId) -> BTreeMap<SystemId, Timestamp> {
        (self.maps.get(&map)).map_or_else(BTreeMap::new, |waits| waits.until.clone())
    }

    pub(super) fn forget(&mut self, map: MapId) {
        self.maps.remove(&map);
    }
}

impl MapWaits {
    /// The characters are at `stays` now, `at`, on the map `map`. Those that
    /// are `dropped` are no longer listed because nothing was heard of them
    /// for too long: they have counted for long enough.
    fn renew(
        &mut self,
        map: &MapState,
        stays: BTreeMap<u64, Stay>,
        at: Timestamp,
        dropped: impl Fn(&Stay) -> bool,
    ) {
        let systems = |stays: &BTreeMap<u64, Stay>| stays.values().map(|s| s.system).collect();
        let is_at = |id: &u64, system| stays.get(id).is_some_and(|now| now.system == system);
        let left: BTreeSet<SystemId> = (self.stays.iter())
            .filter(|(id, was)| !was.is_unsure && !is_at(id, was.system))
            .filter(|(id, was)| stays.contains_key(id) || !dropped(was))
            .map(|(_, was)| was.system)
            .collect();
        if !left.is_empty() {
            // One in K-space without connections shows no chain, so it leaves
            // none either.
            let before = chains(map, &systems(&self.stays));
            let until = Timestamp(at.0 + WAIT_MILLIS);
            let anchored = left.into_iter().filter(|s| before.is_showing(*s));
            self.until.extend(anchored.map(|system| (system, until)));
        }
        if !self.until.is_empty() {
            let now = chains(map, &systems(&stays));
            let is_without_anchor = |s| now.of(s).is_some_and(|chain| !chain.is_anchored());
            self.until.retain(|system, _| is_without_anchor(*system));
        }
        self.stays = stays;
    }
}

impl<S: Sink> Shell<S> {
    /// Hides the chains whose five minutes are over by `at`.
    /// [`start_ending_waits`](Self::start_ending_waits) does this every second.
    pub fn end_waits_at(&self, at: SystemTime) {
        self.shared.end_waits(timestamp(at));
    }

    /// Hides chains as their five minutes are over, until shutdown. It looks
    /// at the clock instead of setting a timer, which a computer that sleeps
    /// would hold up.
    pub fn start_ending_waits(&self) {
        let shared = self.shared.clone();
        self.tasks().push(tokio::spawn(async move {
            loop {
                shared.end_waits(now());
                tokio::time::sleep(TICK).await;
            }
        }));
    }
}

impl<S: Sink> Shared<S> {
    fn end_waits(&self, at: Timestamp) {
        let mut model = self.model();
        model.waits.now = Some(at);
        let mut over = Vec::new();
        for (map, waits) in &mut model.waits.maps {
            let before = waits.until.len();
            waits.until.retain(|_, until| *until > at);
            if waits.until.len() < before {
                over.push(*map);
            }
        }
        for map in over {
            self.changed(&model, Change::WaitOver(map));
        }
    }

    /// [`Shared::changed`] for a `change` with which characters may have moved,
    /// come or gone in any map, or a map may have changed: first starts and
    /// ends the waits this brings. `at` is when, if the caller knows better
    /// than the last look at the clock.
    pub(super) fn anchors_changed(&self, model: &mut Model, change: Change, at: Option<Timestamp>) {
        self.renew_waits(model, at);
        self.changed(model, change);
    }

    fn renew_waits(&self, model: &mut Model, at: Option<Timestamp>) {
        let at = at.or(model.waits.now).unwrap_or_else(now);
        for member in self.installation.members() {
            let id = member.map_id();
            let Some(map) = model.maps.get(&id) else {
                continue;
            };
            let stays = self.placed(model, &member, Some(map)).into_stays();
            let mut waits = model.waits.maps.remove(&id).unwrap_or_default();
            let dropped =
                |was: &Stay| (was.peer.as_ref()).is_some_and(|p| !member.has_report_of(p));
            waits.renew(map, stays, at, dropped);
            model.waits.maps.insert(id, waits);
        }
    }

    /// [`Shared::anchors_changed`] for a `change` that only our characters or
    /// their switches are new in.
    pub(super) fn characters_changed(&self, change: Change) {
        self.anchors_changed(&mut self.model(), change, None);
    }

    /// Ends the waits in the chain of `system` on `map`, which has just lost
    /// a home or a pin that anchored it: it hides at once (D10 of #745). The
    /// map may not have been read since it got that anchor.
    pub(super) fn stop_waiting_in(
        &self,
        model: &mut Model,
        id: MapId,
        map: &MapState,
        system: SystemId,
    ) {
        let chains = chains(map, &BTreeSet::new());
        if let (Some(waits), Some(chain)) = (model.waits.maps.get_mut(&id), chains.of(system)) {
            waits.until.retain(|s, _| !chain.systems.contains(s));
        }
    }
}
