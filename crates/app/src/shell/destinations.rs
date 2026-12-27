//! The Destinations list and the routes to each system on it (spec #614):
//! the `destinations` topic. What a route may use and which one is best is
//! [`Routes`]' to decide. Here is which systems are listed
//! ([`Shared::listed`]), where routes start ([`Shared::route_start`]) and by
//! which settings they are chosen ([`Shared::route_settings`]). The rule
//! numbers are the spec's.
//!
//! The whole topic is worked out anew each time, and never from what was kept
//! of the last time. As connections age, it is made for a time: the one of the
//! last check for ageing connections (S5).

use super::*;
use crate::topic::{
    Destination, Destinations, RouteCounts, RouteEol, RouteMass, RoutePreference, RouteStart,
    SmallestHole,
};

use polarized_runtime::{Route, RouteSettings, Routes, Security, Settings, Space, classify};

/// How often [`Shell::start_ageing_routes`] checks.
const CHECK_INTERVAL: Duration = Duration::from_secs(1);

/// What the Destinations list needs to remember, in memory only.
#[derive(Debug, Default)]
pub(super) struct Kept {
    /// The `destinations` topic as last pushed.
    pushed: Option<Destinations>,
    /// The routes last searched for a push, to ask whether time has changed
    /// them. `None` without a start.
    routes: Option<Routes>,
    /// The time now, for routes: when they were last checked, if ever.
    checked_at: Option<Timestamp>,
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

    /// Chooses which routes are preferred, on every map.
    pub async fn set_route_preference(
        &self,
        preference: RoutePreference,
    ) -> Result<(), CommandError> {
        self.set_for_routes(move |s| s.route_preference = Some(preference.into()))
            .await
    }

    /// Chooses which connections near their end of life routes count on, on
    /// every map.
    pub async fn set_route_eol(&self, eol: RouteEol) -> Result<(), CommandError> {
        self.set_for_routes(move |s| s.route_eol = Some(eol.into()))
            .await
    }

    /// Chooses which connections low on mass routes count on, on every map.
    pub async fn set_route_mass(&self, mass: RouteMass) -> Result<(), CommandError> {
        self.set_for_routes(move |s| s.route_mass = Some(mass.into()))
            .await
    }

    /// Chooses the smallest hole routes may go through, on every map.
    pub async fn set_smallest_route_hole(
        &self,
        smallest: SmallestHole,
    ) -> Result<(), CommandError> {
        self.set_for_routes(move |s| s.route_smallest_hole = Some(smallest.into()))
            .await
    }

    /// Keeps a setting that routes are chosen by, and works them out anew.
    async fn set_for_routes(
        &self,
        set: impl FnOnce(&mut Settings) + Send + 'static,
    ) -> Result<(), CommandError> {
        self.shared.installation.update_settings(set).await?;
        let mut model = self.model();
        // Read with the model locked, as the settings for kills are.
        model.route_settings = self.shared.route_settings().into();
        self.shared.changed(&model, Change::RouteSettings);
        Ok(())
    }
}

impl<S: Sink> Shared<S> {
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
    pub(super) fn renew_destinations<'a>(&self, model: &'a mut Model) -> Option<&'a Destinations> {
        let (topic, routes) = self.destinations_topic(model);
        let kept = &mut model.destinations;
        // Even if the topic is the same, or every check from now on would
        // find that they differ.
        kept.routes = routes;
        if kept.pushed.as_ref() == Some(&topic) {
            return None;
        }
        Some(kept.pushed.insert(topic))
    }

    /// The `destinations` topic for `model`'s active map as of the last
    /// check, and the routes it was made from if there is a start.
    fn destinations_topic(&self, model: &Model) -> (Destinations, Option<Routes>) {
        let at = model.destinations.checked_at.unwrap_or_else(now);
        let settings = self.route_settings();
        let mut topic = Destinations {
            map_id: model.active.map(UiMapId::from),
            start: None,
            preference: settings.preference.into(),
            may_edit_map_wide: false,
            list: Vec::new(),
        };
        // Left, or not arrived yet.
        let Some((member, state)) = self.active_map(model) else {
            return (topic, None);
        };
        let on_map = map_view::drawn(state, &self.present(model, &member, Some(state)));
        topic.may_edit_map_wide = member.may_edit_homes();
        topic.start = self.route_start(model, &member, state, &on_map);
        let start = topic.start.as_ref().map(|start| SystemId(start.system_id));
        let routes = start.map(|start| Routes::find(state, Sde::embedded(), &settings, start, at));
        let line = |(system, sorts): (SystemId, Sorts)| {
            let to = routes.as_ref().map(|routes| routes.to(system));
            let to = to.unwrap_or_default();
            let on_map = on_map.contains(&system);
            let label = || state.systems.get(&system)?.label.clone();
            Destination {
                system_id: system.0,
                system_name: map_view::system_name(system),
                label: on_map.then(label).flatten(),
                on_map,
                home: sorts.home,
                map_wide: sorts.map_wide,
                private: sorts.private,
                is_start: start == Some(system),
                main: to.main.as_ref().map(RouteCounts::from),
                doubtful: to.doubtful.as_ref().map(RouteCounts::from),
            }
        };
        topic.list = self.listed(state).into_iter().map(line).collect();
        topic.list.sort_by_cached_key(place);
        (topic, routes)
    }

    /// The systems on the list for the map `state`, each once (D1).
    fn listed(&self, state: &MapState) -> BTreeMap<SystemId, Sorts> {
        let mut listed: BTreeMap<SystemId, Sorts> = BTreeMap::new();
        for home in state.homes.iter().flat_map(|homes| homes.as_slice()) {
            listed.entry(*home).or_default().home = true;
        }
        listed
    }

    /// By which settings routes are chosen.
    pub(super) fn route_settings(&self) -> RouteSettings {
        self.installation.settings().route_settings()
    }

    /// Where routes start on `member`'s map, `state`, whose cards are
    /// `on_map` (S1).
    fn route_start(
        &self,
        model: &Model,
        member: &Member,
        state: &MapState,
        on_map: &BTreeSet<SystemId>,
    ) -> Option<RouteStart> {
        // One picked by hand stays selected when it leaves the map.
        let system = model.selected(member, Some(state))?;
        let character = if on_map.contains(&system) {
            None
        } else {
            let followed = self.followed_character(model, member, Some(state))?;
            if followed.system != system.0 {
                return None;
            }
            Some(followed.name)
        };
        Some(RouteStart {
            system_id: system.0,
            system_name: map_view::system_name(system),
            character,
        })
    }
}

impl From<&Route<'_>> for RouteCounts {
    fn from(route: &Route<'_>) -> Self {
        let mut counts = Self {
            jumps: route.jumps(),
            ..Self::default()
        };
        for step in &route.steps {
            // J-space is null-sec to a route, and only shown apart (T3).
            *match (classify(step.system), step.security) {
                (Space::JSpace | Space::Thera, _) => &mut counts.j_space,
                (_, Security::High) => &mut counts.high_sec,
                (_, Security::Low) => &mut counts.low_sec,
                (_, Security::Null) => &mut counts.null_sec,
            } += 1;
        }
        counts
    }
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
/// first change is pushed at once; changes in the `window` after a push are
/// combined into one push at its end.
pub(super) async fn push_destinations<S: Sink>(shared: Arc<Shared<S>>, window: Duration) {
    loop {
        shared.wakes.destinations_changed().await;
        let pushed = {
            let mut model = shared.model();
            let renewed = shared.renew_destinations(&mut model);
            renewed.inspect(|topic| shared.sink.emit(*topic)).is_some()
        };
        if pushed {
            // A change during the sleep leaves a permit, so the next
            // `destinations_changed()` returns at once.
            tokio::time::sleep(window).await;
        }
    }
}
