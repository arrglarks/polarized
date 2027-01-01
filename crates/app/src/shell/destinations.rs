//! The Destinations list and the routes to each system on it (spec #614):
//! the `destinations` topic. What a route may use and which one is best is
//! [`Routes`]' to decide. Here is which systems are listed
//! ([`listed`]), where routes start ([`Shared::route_start`]), by
//! which settings they are chosen ([`Memory::settings`]) and which
//! destination is picked ([`Shell::pick_destination`]). The rule numbers are
//! the spec's.
//!
//! The whole topic is worked out anew each time, and never from what was kept
//! of the last time. As connections age, it is made for a time: now.

use super::*;
use crate::topic::{
    Destination, Destinations, FullRoute, PickedDestination, RouteChoice, RouteCounts, RouteEntry,
    RouteEol, RouteMass, RouteNote, RoutePreference, RouteSpace, RouteStart, RouteSystem,
    SmallestHole, UndoAction,
};

use polarized_runtime::{
    Entered, Note, Route, RouteSettings, Routes, RoutesTo, Security, Settings, Space, TargetClass,
    classify,
};

/// The most private destinations there can be (D8).
const MAX_PRIVATE_DESTINATIONS: usize = 100;

/// How often [`Shell::start_ageing_routes`] checks.
const CHECK_INTERVAL: Duration = Duration::from_secs(1);

/// What the Destinations list needs to remember, in memory only.
#[derive(Debug, Default)]
pub(super) struct Memory {
    /// The private destinations, as the installation's settings have them.
    private: BTreeSet<SystemId>,
    /// By which settings routes are chosen, as the installation's settings
    /// have them.
    settings: RouteSettings,
    /// The `destinations` topic as last pushed.
    pushed: Option<Destinations>,
    /// The routes last searched for a push, to ask whether time has changed
    /// them. `None` without a start.
    routes: Option<Routes>,
    /// The time the routes were last checked for, if ever. They are never
    /// searched for an earlier one, which would bring back what that check
    /// took away.
    checked_at: Option<Timestamp>,
    /// The destination whose route is shown (T5), on the active map.
    picked: Option<SystemId>,
}

impl Memory {
    /// Another map is active: nothing is picked there yet, and no routes were
    /// searched.
    pub(super) fn end_pick(&mut self) {
        self.picked = None;
        self.routes = None;
    }
}

/// Why a system is on the list (D1): for one reason or for several.
#[derive(Debug, Clone, Copy, Default)]
struct Sorts {
    home: bool,
    map_wide: bool,
    private: bool,
}

impl<S: Sink> Shell<S> {
    /// The `destinations` topic's current value.
    pub fn get_destinations(&self) -> Destinations {
        self.shared.destinations_topic(&self.model()).0
    }

    /// Has the routes searched again if any connection stands otherwise at
    /// `at` than when they were found (S5).
    /// [`start_ageing_routes`](Self::start_ageing_routes) does this every
    /// second.
    pub fn age_routes_at(&self, at: SystemTime) {
        self.shared.age_routes(timestamp(at))
    }

    /// Keeps the routes right as connections age, until shutdown. It looks
    /// every second rather than when the next change is due, which a computer
    /// that sleeps would miss.
    pub fn start_ageing_routes(&self) {
        let shared = self.shared.clone();
        self.tasks().push(tokio::spawn(async move {
            loop {
                shared.age_routes(now());
                tokio::time::sleep(CHECK_INTERVAL).await;
            }
        }));
    }

    /// Picks `system`, one of the active map's destinations, or none (T5).
    pub fn pick_destination(&self, system: Option<u32>) -> Result<(), CommandError> {
        let mut model = self.model();
        let picked = system.map(SystemId);
        if let Some(system) = picked {
            let map = self.shared.active_map(&model);
            if !map.is_some_and(|(_, state)| listed(&model, state).contains_key(&system)) {
                return Err(CommandError::new(
                    ErrorKind::InvalidArgument,
                    format!("{} isn't a destination", map_view::system_name(system)),
                ));
            }
        }
        if let Some(member) = self.shared.active_member(&model) {
            (self.shared).change_on_screen(&mut model, &member, |model| model.pick(picked));
        }
        self.shared.changed(&model, Change::Destinations);
        Ok(())
    }

    /// Puts `system` on this installation's own list, which every map shows
    /// (D7). One that is on it already stays as it is. Refused once there are
    /// [`MAX_PRIVATE_DESTINATIONS`].
    pub async fn add_private_destination(&self, system: u32) -> Result<(), CommandError> {
        let system = args::known_system(system)?;
        let add = move |settings: &mut Settings| {
            let private = &mut settings.private_destinations;
            let room = private.len() < MAX_PRIVATE_DESTINATIONS || private.contains(&system);
            if room {
                private.insert(system);
            }
            room
        };
        let added = self.shared.change_settings(add, Change::Destinations);
        if !added.await? {
            return Err(CommandError::new(
                ErrorKind::InvalidArgument,
                format!(
                    "you can have at most {MAX_PRIVATE_DESTINATIONS} private destinations; \
                     remove one first"
                ),
            ));
        }
        Ok(())
    }

    /// Takes `system` off this installation's own list. If its line leaves
    /// the active map's list with that, and `offer_undo` says that the caller
    /// wants one, the removal gets the undo toast (L9).
    pub async fn remove_private_destination(
        &self,
        system: u32,
        offer_undo: bool,
    ) -> Result<(), CommandError> {
        let system = args::known_system(system)?;
        let remove = move |settings: &mut Settings| settings.private_destinations.remove(&system);
        let removed = self.shared.change_settings(remove, Change::Destinations);
        let removed = removed.await?;
        // The undo belongs to the map that is shown.
        let active = self.shared.active_member(&self.model());
        if let Some(member) = active.filter(|_| removed && offer_undo) {
            let action = UndoAction::RemovedPrivateDestination {
                system: map_view::system_name(system),
            };
            let undoable = undo::Undoable::PrivateDestination(system);
            self.offer_undo(&member, system, action, undoable).await;
        }
        Ok(())
    }

    /// Offers to undo that `system` was taken off a list, if its line has
    /// left the list of `member`'s map with that, and that map is the active
    /// one (L9). It stays if it is there for another reason.
    async fn offer_undo(
        &self,
        member: &Member,
        system: SystemId,
        action: UndoAction,
        undoable: undo::Undoable,
    ) {
        // As the edits so far left it: the model follows the document a
        // moment later.
        let Ok(state) = member.state().await else {
            return;
        };
        let map = member.map_id();
        let mut model = self.model();
        if model.active == Some(map) && !listed(&model, &state).contains_key(&system) {
            model.keep_for_undo(self.sink(), map, action, undoable);
        }
    }

    /// Makes `system` a destination for every member of the map. One that is
    /// already stays as it is. Refused to a member that may not edit the
    /// homes, for a home, and past the limit (D2, D6, D8).
    pub async fn add_map_destination(
        &self,
        map_id: UiMapId,
        system: u32,
    ) -> Result<(), CommandError> {
        let member = self.member(&map_id)?;
        let system = args::known_system(system)?;
        member.add_map_destination(system, now()).await?;
        Ok(())
    }

    /// Takes `system` off the map's own list, for every member. Refused to
    /// one that may not edit the homes. If its line leaves the list with
    /// that, and `offer_undo` says that the caller wants one, the removal
    /// gets the undo toast (L9).
    pub async fn remove_map_destination(
        &self,
        map_id: UiMapId,
        system: u32,
        offer_undo: bool,
    ) -> Result<(), CommandError> {
        let member = self.member(&map_id)?;
        let system = args::known_system(system)?;
        let Some(removed) = member.remove_map_destination(system).await? else {
            return Ok(());
        };
        if offer_undo {
            let action = UndoAction::RemovedMapDestination {
                system: map_view::system_name(system),
            };
            let undoable = undo::Undoable::MapDestination(removed);
            self.offer_undo(&member, system, action, undoable).await;
        }
        Ok(())
    }

    /// Test fixture: writes these entries into the document of map `map_id`
    /// whoever may, as a modified client does. Built only with the
    /// `fixtures` feature.
    #[cfg(feature = "fixtures")]
    pub async fn write_map_destinations(&self, map_id: &UiMapId, systems: Vec<u32>) {
        let member = self.member(map_id).expect("a map");
        let systems = systems.into_iter().map(SystemId).collect();
        let written = member.write_map_destinations(systems, now()).await;
        written.expect("written");
    }

    /// Chooses which routes are preferred, on every map.
    pub async fn set_route_preference(
        &self,
        preference: RoutePreference,
    ) -> Result<(), CommandError> {
        let set = move |s: &mut Settings| s.route_preference = Some(preference.into());
        self.shared
            .change_settings(set, Change::RouteSettings)
            .await
    }

    /// Chooses which connections near their end of life routes count on, on
    /// every map.
    pub async fn set_route_eol(&self, eol: RouteEol) -> Result<(), CommandError> {
        let set = move |s: &mut Settings| s.route_eol = Some(eol.into());
        self.shared
            .change_settings(set, Change::RouteSettings)
            .await
    }

    /// Chooses which connections low on mass routes count on, on every map.
    pub async fn set_route_mass(&self, mass: RouteMass) -> Result<(), CommandError> {
        let set = move |s: &mut Settings| s.route_mass = Some(mass.into());
        self.shared
            .change_settings(set, Change::RouteSettings)
            .await
    }

    /// Chooses the smallest hole routes may go through, on every map.
    pub async fn set_smallest_route_hole(
        &self,
        smallest: SmallestHole,
    ) -> Result<(), CommandError> {
        let set = move |s: &mut Settings| s.route_smallest_hole = Some(smallest.into());
        self.shared
            .change_settings(set, Change::RouteSettings)
            .await
    }
}

impl Model {
    /// Keeps what the installation's `settings` say of destinations and
    /// routes.
    pub(super) fn keep_destination_settings(&mut self, settings: &Settings) {
        (self.destinations.private).clone_from(&settings.private_destinations);
        self.destinations.settings = settings.route_settings();
        self.route_settings = settings.into();
    }

    /// Picks `system`, or nothing. The main route shows first at each pick
    /// (B2), which the UI says only once it has picked.
    fn pick(&mut self, system: Option<SystemId>) {
        self.destinations.picked = system;
        let on_screen = self.active.and_then(|map| self.on_screen.get_mut(&map));
        if let Some(route) = on_screen.and_then(|on_screen| on_screen.route.as_mut()) {
            *route = RouteChoice::Main;
        }
    }

    /// The systems whose chains the route goes through that the UI shows in
    /// `map` (D9 of #745). None without one.
    pub(super) fn route_goes_through(&self, map: MapId) -> BTreeSet<SystemId> {
        let Some((choice, picked, routes)) = self.route_shown(map) else {
            return BTreeSet::new();
        };
        goes_through(routes.to(picked), choice)
    }

    /// The same with `map` as it is in `state`, before or after an edit, for
    /// which the routes are searched anew.
    pub(super) fn route_would_go_through(
        &self,
        map: MapId,
        state: &MapState,
    ) -> BTreeSet<SystemId> {
        let Some((choice, picked, routes)) = self.route_shown(map) else {
            return BTreeSet::new();
        };
        if !listed(self, state).contains_key(&picked) {
            return BTreeSet::new();
        }
        let routes = self.find_routes(state, routes.start());
        goes_through(routes.to(picked), choice)
    }

    /// Which route the UI shows in `map`, where that leads, and the routes
    /// last searched. `None` if it shows none.
    fn route_shown(&self, map: MapId) -> Option<(RouteChoice, SystemId, &Routes)> {
        let choice = self.on_screen.get(&map)?.route?;
        let Memory { picked, routes, .. } = &self.destinations;
        let is_active = self.active == Some(map);
        Some((choice, (*picked).filter(|_| is_active)?, routes.as_ref()?))
    }

    /// The routes from `start` on the map `state` as of now, by the settings.
    fn find_routes(&self, state: &MapState, start: SystemId) -> Routes {
        let now = now();
        let Memory {
            settings,
            checked_at,
            ..
        } = &self.destinations;
        let at = checked_at.map_or(now, |checked_at| checked_at.max(now));
        Routes::find(state, Sde::embedded(), settings, start, at)
    }
}

/// The systems whose chains the one of `routes` goes through that shows for
/// `choice`: the only one, if there aren't two.
fn goes_through(routes: RoutesTo<'_>, choice: RouteChoice) -> BTreeSet<SystemId> {
    let RoutesTo { main, doubtful } = routes;
    let shown = match choice {
        RouteChoice::Main => main.or(doubtful),
        RouteChoice::Doubtful => doubtful.or(main),
    };
    shown.map(|route| route.goes_through()).unwrap_or_default()
}

impl<S: Sink> Shared<S> {
    /// Makes `change` to the settings `destinations` is made from, has the
    /// model keep them and says that `happened` did. Gives what `change`
    /// returned.
    ///
    /// These changes go one at a time, so that the model ends up with the
    /// last one's. Reading the settings with the model locked would do that
    /// too, but may wait for the disk.
    async fn change_settings<T: Send + 'static>(
        &self,
        change: impl FnOnce(&mut Settings) -> T + Send + 'static,
        happened: Change,
    ) -> Result<T, CommandError> {
        let _changing = self.changing_destination_settings.lock().await;
        let and_read = move |settings: &mut Settings| (change(settings), settings.clone());
        let (changed, settings) = self.installation.update_settings(and_read).await?;
        let mut model = self.model();
        model.keep_destination_settings(&settings);
        self.changed(&model, happened);
        Ok(changed)
    }

    /// Undoes the removal of `system` from this installation's own list. It
    /// isn't held to the limit, and one that is listed again stays as it is
    /// (L10).
    pub(super) async fn put_back_private_destination(
        &self,
        system: SystemId,
    ) -> Result<(), CommandError> {
        let put_back = move |settings: &mut Settings| settings.private_destinations.insert(system);
        self.change_settings(put_back, Change::Destinations).await?;
        Ok(())
    }

    fn age_routes(&self, at: Timestamp) {
        let mut model = self.model();
        model.destinations.checked_at = Some(at);
        let routes = model.destinations.routes.as_ref();
        if routes.is_some_and(|routes| routes.standing_differs_at(at)) {
            self.changed(&model, Change::Destinations);
        }
    }

    /// Works out the `destinations` topic for the next push and keeps it in
    /// `model`, with its routes. Gives it if it differs from the last push.
    /// A hidden chain that the route on screen goes through now shows, and one
    /// that it no longer does hides.
    pub(super) fn renew_destinations<'a>(&self, model: &'a mut Model) -> Option<&'a Destinations> {
        let (topic, routes) = self.destinations_topic(model);
        let keep = |model: &mut Model| {
            let kept = &mut model.destinations;
            // Even if the topic is the same, or every check from now on would
            // find that they differ.
            kept.routes = routes;
            if topic.picked.is_none() {
                // The picked one has left the list, and stays unpicked if it
                // comes back (T5).
                kept.picked = None;
            }
        };
        match self.active_member(model) {
            Some(member) => self.change_on_screen(model, &member, keep),
            None => keep(model),
        }
        let kept = &mut model.destinations;
        if kept.pushed.as_ref() == Some(&topic) {
            return None;
        }
        Some(kept.pushed.insert(topic))
    }

    /// The `destinations` topic for `model`'s active map as of now, and the
    /// routes it was made from if there is a start.
    fn destinations_topic(&self, model: &Model) -> (Destinations, Option<Routes>) {
        let mut topic = Destinations {
            map_id: model.active.map(UiMapId::from),
            start: None,
            preference: model.destinations.settings.preference.into(),
            may_edit_map_wide: false,
            list: Vec::new(),
            picked: None,
        };
        // Left, or not arrived yet.
        let Some((member, state)) = self.active_map(model) else {
            return (topic, None);
        };
        let placed = self.placed(model, &member, Some(state));
        let chains = placed.chains();
        topic.may_edit_map_wide = member.may_edit_homes();
        topic.start = self.route_start(&placed, &chains);
        let start = topic.start.as_ref().map(|start| SystemId(start.system_id));
        let routes = start.map(|start| model.find_routes(state, start));
        let to = |system| match &routes {
            Some(routes) => routes.to(system),
            None => RoutesTo::default(),
        };
        let line = |(system, sorts): (SystemId, Sorts)| {
            let to = to(system);
            let showing = chains.is_showing(system);
            let label = || state.systems.get(&system)?.label.clone();
            Destination {
                system_id: system.0,
                system_name: map_view::system_name(system),
                label: showing.then(label).flatten(),
                showing,
                home: sorts.home,
                map_wide: sorts.map_wide,
                private: sorts.private,
                is_start: start == Some(system),
                main: to.main.as_ref().map(RouteCounts::from),
                doubtful: to.doubtful.as_ref().map(RouteCounts::from),
            }
        };
        let listed = listed(model, state);
        let picked = model.destinations.picked;
        topic.picked = picked
            .filter(|system| listed.contains_key(system))
            .map(|system| {
                let RoutesTo { main, doubtful } = to(system);
                PickedDestination {
                    system_id: system.0,
                    main: main.map(|route| full_route(state, &route)),
                    doubtful: doubtful.map(|route| full_route(state, &route)),
                }
            });
        topic.list = listed.into_iter().map(line).collect();
        topic.list.sort_by_cached_key(place);
        (topic, routes)
    }

    /// Where routes start on `placed`'s map, whose chains are `chains` (S1):
    /// at the selected system, or if none shows as selected, where the
    /// followed character is (#790).
    fn route_start(&self, placed: &Placed<'_>, chains: &Chains) -> Option<RouteStart> {
        // One picked by hand stays selected when it leaves the view.
        let selected = placed.selected().filter(|s| chains.is_showing(*s));
        let (system, character) = match selected {
            Some(system) => (system, None),
            None => {
                let followed = self.followed_character(placed)?;
                (SystemId(followed.system), Some(followed.name))
            }
        };
        Some(RouteStart {
            system_id: system.0,
            system_name: map_view::system_name(system),
            character,
        })
    }
}

/// The systems on `model`'s list for the map `state`, each once (D1).
fn listed(model: &Model, state: &MapState) -> BTreeMap<SystemId, Sorts> {
    let mut listed: BTreeMap<SystemId, Sorts> = BTreeMap::new();
    for home in state.homes.iter().flat_map(|homes| homes.as_slice()) {
        listed.entry(*home).or_default().home = true;
    }
    // One that this version doesn't know isn't shown (D5).
    let known = |system: &&SystemId| Sde::embedded().system(**system).is_some();
    for system in state.map_destinations.keys().filter(known) {
        // A home with an entry shows as a home only (D6).
        if !state.is_home(*system) {
            listed.entry(*system).or_default().map_wide = true;
        }
    }
    for system in model.destinations.private.iter().filter(known) {
        listed.entry(*system).or_default().private = true;
    }
    listed
}

impl From<&Route<'_>> for RouteCounts {
    fn from(route: &Route<'_>) -> Self {
        let mut counts = Self {
            jumps: route.jumps(),
            ..Self::default()
        };
        for step in &route.steps {
            *match space(step.system, step.security) {
                RouteSpace::HighSec => &mut counts.high_sec,
                RouteSpace::LowSec => &mut counts.low_sec,
                RouteSpace::NullSec => &mut counts.null_sec,
                RouteSpace::JSpace => &mut counts.j_space,
            } += 1;
        }
        counts
    }
}

/// The space `system`, of this security, is shown as. J-space is null-sec to
/// a route, and only shown apart (T3).
fn space(system: SystemId, security: Security) -> RouteSpace {
    match (classify(system), security) {
        (Space::JSpace | Space::Thera, _) => RouteSpace::JSpace,
        (_, Security::High) => RouteSpace::HighSec,
        (_, Security::Low) => RouteSpace::LowSec,
        (_, Security::Null) => RouteSpace::NullSec,
    }
}

/// `route`, found on the map `state`, with every system on it and its notes
/// (T2).
fn full_route(state: &MapState, route: &Route<'_>) -> FullRoute {
    let mut systems = vec![route_system(route.start, None)];
    let mut from = route.start;
    for step in &route.steps {
        let entered = match step.entered {
            Entered::Gate => RouteEntry::Gate,
            Entered::Connection {
                connection,
                doubtful,
            } => RouteEntry::Connection(map_view::route_connection(
                state, connection, from, doubtful,
            )),
        };
        systems.push(route_system(step.system, Some(entered)));
        from = step.system;
    }
    FullRoute {
        systems,
        notes: route.notes().into_iter().map(route_note).collect(),
    }
}

fn route_note(note: Note) -> RouteNote {
    match note {
        Note::GateLock => RouteNote::GateLock,
        Note::PochvenStanding(home) => RouteNote::Standing {
            system_name: map_view::system_name(home),
        },
    }
}

/// `id` as a system on a route that enters it as `entered` says.
fn route_system(id: SystemId, entered: Option<RouteEntry>) -> RouteSystem {
    let sde = Sde::embedded();
    let system = sde.system(id);
    let status = system.map(|s| s.security);
    let region = system.and_then(|s| sde.region(s.region));
    RouteSystem {
        system_id: id.0,
        system_name: map_view::system_name(id),
        region: region.map(|r| r.name.clone()),
        security: status.map(shown_security),
        class: system.and_then(|s| s.class).map(TargetClass::short_name),
        space: space(id, Security::of(status)),
        entered,
    }
}

/// A security status as EVE shows it: to one decimal, and never `0.0` for
/// one above that.
fn shown_security(status: f64) -> String {
    let tenths = if status > 0.0 {
        (status * 10.0).round().max(1.0)
    } else {
        (status * 10.0).round()
    };
    // Adding 0 makes a negative zero positive.
    format!("{:.1}", tenths / 10.0 + 0.0)
}

/// Where `destination` goes in the list (L5): the lowest comes first.
fn place(destination: &Destination) -> (Reach, String, u32) {
    let reach = match destination {
        Destination { is_start: true, .. } => Reach::Here,
        Destination {
            main: Some(main), ..
        } => Reach::By(main.jumps),
        Destination {
            doubtful: Some(doubtful),
            ..
        } => Reach::Doubtfully(doubtful.jumps),
        _ => Reach::Never,
    };
    let name = destination.system_name.to_lowercase();
    (reach, name, destination.system_id)
}

/// How a destination is reached from the start, the best first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Reach {
    Here,
    /// In this many jumps by the main route.
    By(u32),
    /// Only through a doubtful connection, in this many jumps.
    Doubtfully(u32),
    Never,
}

/// Pushes `destinations` whenever it differs from the last push (S6). The
/// first change is looked at at once; changes in the `window` after that are
/// combined and looked at together at its end, as for `active_map_view`, so
/// that a peer's many small edits don't bring a search each.
pub(super) async fn push_destinations<S: Sink>(shared: Arc<Shared<S>>, window: Duration) {
    loop {
        shared.wakes.destinations_changed().await;
        {
            let mut model = shared.model();
            if let Some(topic) = shared.renew_destinations(&mut model) {
                shared.sink.emit(topic);
            }
        }
        // A change during the sleep leaves a permit, so the next
        // `destinations_changed()` returns at once.
        tokio::time::sleep(window).await;
    }
}
