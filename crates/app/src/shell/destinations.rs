//! The Destinations list and the routes to each system on it (spec #614):
//! the `destinations` topic. What a route may use and which one is best is
//! [`Routes`]' to decide. Here is which systems are listed
//! ([`Shared::listed`]), where routes start ([`Shared::route_start`]) and by
//! which settings they are chosen ([`Shared::route_settings`]). The rule
//! numbers are the spec's.
//!
//! The whole topic is worked out anew each time, with nothing kept from the
//! last time but what was pushed. It is made for a time, as connections age.

use super::*;
use crate::topic::{Destination, Destinations, RouteCounts, RoutePreference, RouteStart};

use polarized_runtime::{Route, RouteSettings, Routes, Security, Space, classify};

/// What the Destinations list needs to remember, in memory only.
#[derive(Debug, Default)]
pub(super) struct Kept {
    /// The `destinations` topic as last pushed.
    pub(super) pushed: Option<Destinations>,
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
        self.shared.destinations_topic(&self.model(), now())
    }

    /// Chooses which routes are preferred, on every map.
    pub async fn set_route_preference(
        &self,
        preference: RoutePreference,
    ) -> Result<(), CommandError> {
        self.shared
            .installation
            .update_settings(move |s| s.route_preference = Some(preference.into()))
            .await?;
        self.route_settings_changed();
        Ok(())
    }

    fn route_settings_changed(&self) {
        let mut model = self.model();
        // Read with the model locked, as the settings for kills are.
        model.route_settings = self.shared.route_settings().into();
        self.shared.changed(&model, Change::RouteSettings);
    }
}

impl<S: Sink> Shared<S> {
    /// The `destinations` topic for `model`'s active map, with the routes as
    /// they are at `at`.
    pub(super) fn destinations_topic(&self, model: &Model, at: Timestamp) -> Destinations {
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
            return topic;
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
        topic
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
            let destinations = shared.destinations_topic(&model, now());
            let changed = model.destinations.pushed.as_ref() != Some(&destinations);
            if changed {
                shared.sink.emit(&destinations);
                model.destinations.pushed = Some(destinations);
            }
            changed
        };
        if pushed {
            // A change during the sleep leaves a permit, so the next
            // `destinations_changed()` returns at once.
            tokio::time::sleep(window).await;
        }
    }
}
