//! Routes over stargates and a map's connections (spec #614, sections 1 and
//! 2), through `Routes`, on small made-up gate graphs. The scenario numbers
//! are the spec's. Those that need the bundled data are in `polarized-sde`.

use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use polarized_core::{
    ActorId, Connection, ConnectionId, Entered, EolStage, GateGraph, HoleSpawns, HoleType,
    HoleTypeInfo, HoleTypes, MapDocument, MapId, MapName, MapState, MassState, Note, Preference,
    Report, Route, RouteSettings, Routes, Security, SigId, SignatureKey, Size, SpawnClass,
    SystemClasses, SystemId, SystemSecurity, TargetClass, Timestamp, listed_as,
};

const A: SystemId = SystemId(1);
const B: SystemId = SystemId(2);
const C: SystemId = SystemId(3);
const D: SystemId = SystemId(4);
const E: SystemId = SystemId(5);
const F: SystemId = SystemId(6);

const ZARZAKH: SystemId = SystemId(30_100_000);
const KINO: SystemId = SystemId(30_001_372);

const LOW: f64 = 0.3;
const NULL: f64 = -0.2;

/// Made-up static data: stargates, and the security of the systems that
/// aren't 1.0. The hole types are real ones.
#[derive(Default)]
struct World {
    gates: Vec<(SystemId, SystemId)>,
    security: BTreeMap<SystemId, f64>,
    classes: BTreeMap<SystemId, TargetClass>,
}

/// High-sec systems joined by these stargates.
fn gates(gates: &[(SystemId, SystemId)]) -> World {
    World {
        gates: gates.to_vec(),
        ..World::default()
    }
}

impl World {
    /// The same with these systems of security `security`.
    fn with(mut self, security: f64, systems: &[SystemId]) -> Self {
        self.security.extend(systems.iter().map(|&s| (s, security)));
        self
    }

    /// A line of gates from `from` to `to`, `jumps` long, through systems
    /// from ID `first` on that are nowhere else.
    fn and_line(mut self, from: SystemId, to: SystemId, jumps: u32, first: u32) -> Self {
        let mut last = from;
        for id in (first..).map(SystemId).take(jumps as usize - 1) {
            self.gates.push((last, id));
            last = id;
        }
        self.gates.push((last, to));
        self
    }
}

impl GateGraph for World {
    fn gate_neighbours(&self, system: SystemId) -> impl Iterator<Item = SystemId> {
        self.gates.iter().filter_map(move |&(a, b)| match system {
            s if s == a => Some(b),
            s if s == b => Some(a),
            _ => None,
        })
    }
}

impl SystemSecurity for World {
    fn security_of(&self, system: SystemId) -> Option<f64> {
        Some(self.security.get(&system).copied().unwrap_or(1.0))
    }
}

impl SystemClasses for World {
    fn class_of(&self, system: SystemId) -> Option<TargetClass> {
        self.classes.get(&system).copied()
    }
}

/// Code, lifetime in hours, max jump mass, and the J-space class it spawns
/// in and leads to.
const HOLE_TYPES: [(&str, u64, u64, u8); 4] = [
    ("H296", 24, 2_000_000_000, 5), // XL
    ("D845", 24, 375_000_000, 3),   // L
    ("Z971", 16, 62_000_000, 1),    // M
    ("C729", 48, 410_000_000, 2),   // L, and the longest lifetime
];

fn hole_type(code: &str) -> HoleType {
    HoleType::parse(code).unwrap()
}

impl HoleTypes for World {
    fn lookup(&self, hole_type: &HoleType) -> Option<HoleTypeInfo> {
        let &(_, hours, max_jump_mass_kg, class) = HOLE_TYPES
            .iter()
            .find(|(code, ..)| *code == hole_type.as_str())?;
        Some(HoleTypeInfo {
            lifetime: Duration::from_secs(hours * 3600),
            max_mass_kg: 3_000_000_000,
            max_jump_mass_kg,
            target: Some(TargetClass::Wormhole(class)),
        })
    }

    fn longest_lifetime(&self) -> Duration {
        Duration::from_secs(48 * 3600)
    }
}

impl HoleSpawns for World {
    fn hole_type_codes(&self) -> Vec<HoleType> {
        HOLE_TYPES.map(|(code, ..)| hole_type(code)).to_vec()
    }

    fn spawn_classes(&self, hole_type: &HoleType) -> Option<Vec<SpawnClass>> {
        let class = self.lookup(hole_type)?.target?;
        Some(vec![SpawnClass {
            class,
            shattered_only: false,
        }])
    }

    fn statics_of(&self, _: SystemId) -> Vec<HoleType> {
        Vec::new()
    }
}

/// The time most routes here are for.
const NOW: Timestamp = Timestamp(1_800_000_000_000);

/// A fresh connection of a known type.
fn hole(a: SystemId, b: SystemId) -> Connection {
    let mut connection = Connection::new(a, b, NOW).unwrap();
    connection.low_wormhole.hole_type = Some(hole_type("H296"));
    connection
}

/// A map that shows these connections.
fn map(connections: impl IntoIterator<Item = Connection>) -> MapState {
    let name = MapName::new("Chain".into()).unwrap();
    let mut state = MapDocument::create(MapId([1; 16]), name, ActorId(vec![1; 16]))
        .state()
        .unwrap();
    state.connections = connections.into_iter().map(|c| (c.id, c)).collect();
    state
}

/// The routes from A, with the default settings.
fn from_a(world: &World, map: &MapState) -> Routes {
    Routes::find(map, world, &RouteSettings::default(), A, NOW)
}

/// The routes from A by `preference`, with the other settings the default.
fn by(preference: Preference, world: &World, map: &MapState) -> Routes {
    let settings = RouteSettings {
        preference,
        ..RouteSettings::default()
    };
    Routes::find(map, world, &settings, A, NOW)
}

const PREFERENCES: [Preference; 3] = [
    Preference::Shorter,
    Preference::Safer,
    Preference::LessSecure,
];

/// The main and the doubtful route to `to`, each as [`text`].
fn both(routes: &Routes, to: SystemId) -> [String; 2] {
    let found = routes.to(to);
    [text(found.main), text(found.doubtful)]
}

/// A route as text: systems 1 to 26 as `A` to `Z`, with `-` for a gate, `~`
/// for a connection and `?` for a doubtful one.
fn text(route: Option<Route>) -> String {
    let Some(route) = route else {
        return "none".into();
    };
    let name = |s: SystemId| match s.0 {
        n @ 1..=26 => char::from(b'A' + n as u8 - 1).to_string(),
        n => n.to_string(),
    };
    // Two real systems have rules of their own.
    let name = |s: SystemId| match s {
        ZARZAKH => "(Zarzakh)".into(),
        KINO => "(Kino)".into(),
        s => name(s),
    };
    let mut text = name(route.start);
    for step in &route.steps {
        text += match step.entered {
            Entered::Gate => "-",
            Entered::Connection {
                doubtful: false, ..
            } => "~",
            Entered::Connection { doubtful: true, .. } => "?",
        };
        text += &name(step.system);
    }
    text
}

/// The time `hours` hours before [`NOW`].
fn hours_ago(hours: i64) -> Timestamp {
    Timestamp(NOW.0 - hours * HOUR)
}

/// An hour in milliseconds.
const HOUR: i64 = 3_600_000;

fn eol(connection: Connection, stage: EolStage, at: Timestamp) -> Connection {
    Connection {
        eol: Some(report(stage, at)),
        ..connection
    }
}

fn mass(connection: Connection, state: MassState) -> Connection {
    Connection {
        mass: Some(report(state, NOW)),
        ..connection
    }
}

/// A connection that is doubtful by the default settings.
fn doubtful(a: SystemId, b: SystemId) -> Connection {
    mass(hole(a, b), MassState::Critical)
}

fn collapsed(connection: Connection) -> Connection {
    Connection {
        collapsed: Some(report((), NOW)),
        ..connection
    }
}

fn first_seen(connection: Connection, first_seen: Timestamp) -> Connection {
    Connection {
        first_seen,
        ..connection
    }
}

/// `connection` with `code` as its only hole type, or none known.
fn typed(mut connection: Connection, code: Option<&str>) -> Connection {
    connection.low_wormhole.hole_type = code.map(hole_type);
    connection
}

/// `connection` founded on signature `sig` in its low system.
fn founded(connection: Connection, sig: &str) -> Connection {
    let (low, high) = (connection.id.low(), connection.id.high());
    let founding = SignatureKey {
        system_id: low,
        sig_id: SigId::parse(sig).unwrap(),
    };
    Connection {
        id: ConnectionId::founded(low, high, founding).unwrap(),
        ..connection
    }
}

fn report<T>(value: T, at: Timestamp) -> Report<T> {
    Report {
        value,
        at,
        by: ActorId(vec![1; 16]),
    }
}

/// How a route may use the only connection there is: "main", "doubtful" or
/// "never".
fn use_of(connection: Connection, settings: &RouteSettings) -> &'static str {
    let (from, to) = (connection.id.low(), connection.id.high());
    use_in(&World::default(), map([connection]), settings, from, to)
}

/// How a route from `from` to `to` may use the connections of `map`, which
/// are all between the two.
fn use_in(
    world: &World,
    map: MapState,
    settings: &RouteSettings,
    from: SystemId,
    to: SystemId,
) -> &'static str {
    let routes = Routes::find(&map, world, settings, from, NOW);
    let found = routes.to(to);
    match (text(found.main).as_str(), text(found.doubtful).as_str()) {
        ("none", "none") => "never",
        ("A~B", "none") => "main",
        ("none", "A?B") => "doubtful",
        other => panic!("unexpected routes {other:?}"),
    }
}

// 1
#[test]
fn a_route_mixes_gates_and_connections_for_the_fewest_jumps() {
    let world = gates(&[(A, B), (C, D)]).and_line(A, D, 10, 100);
    let routes = from_a(&world, &map([hole(B, C)]));

    let route = routes.to(D).main.unwrap();

    assert_eq!(route.jumps(), 3);
    assert_eq!(text(Some(route)), "A-B~C-D");
}

/// D9 of #745: a member checks the connections a route takes, so a chain it
/// only passes by gate doesn't count.
#[test]
fn a_route_goes_through_its_start_and_what_its_connections_join() {
    let world = gates(&[(A, B), (C, D), (D, E)]);
    let routes = from_a(&world, &map([hole(B, C)]));

    let through = |to: SystemId| routes.to(to).main.unwrap().goes_through();

    assert_eq!(through(E), BTreeSet::from([A, B, C]));
    assert_eq!(through(B), BTreeSet::from([A]));
    assert_eq!(through(A), BTreeSet::from([A]));
}

// L13
#[test]
fn by_default_routes_are_shorter_and_count_on_eol_4h_and_reduced_mass_in_any_size() {
    let expected = RouteSettings {
        preference: Preference::Shorter,
        eol: Some(EolStage::Eol4h),
        mass: Some(MassState::Reduced),
        smallest_hole: None,
    };
    assert_eq!(RouteSettings::default(), expected);
}

// 2
#[test]
fn a_connection_that_is_gone_is_never_used_whatever_the_settings() {
    let everything = RouteSettings {
        eol: Some(EolStage::Eol1h),
        mass: Some(MassState::Critical),
        ..RouteSettings::default()
    };
    let removed = Connection {
        removed_at: Some(NOW),
        ..hole(A, B)
    };
    for (gone, why) in [
        (collapsed(hole(A, B)), "collapsed"),
        (removed, "removed"),
        (first_seen(hole(A, B), hours_ago(24)), "expired by its type"),
        (
            eol(hole(A, B), EolStage::Eol1h, hours_ago(1)),
            "expired by its report",
        ),
    ] {
        assert_eq!(use_of(gone, &everything), "never", "{why}");
    }
}

// 2: a pair's bare entry and its only founded one are one connection (C1).
#[test]
fn a_connection_shown_as_one_with_a_collapsed_entry_is_never_used() {
    let bare = hole(A, B);
    let twin = founded(hole(A, B), "ABC-123");
    for entries in [
        [collapsed(bare.clone()), twin.clone()],
        [bare.clone(), collapsed(twin.clone())],
    ] {
        let used = use_in(
            &World::default(),
            map(entries),
            &RouteSettings::default(),
            A,
            B,
        );
        assert_eq!(used, "never");
    }
}

// C1: what is known of either entry is known of the one connection.
#[test]
fn a_connection_recorded_as_two_entries_is_named_once_with_what_both_know() {
    let bare = mass(typed(hole(A, B), None), MassState::Reduced);
    let twin = founded(hole(A, B), "ABC-123");
    let state = map([bare, twin.clone()]);
    let routes = from_a(&World::default(), &state);

    let route = routes.to(B).main.unwrap();

    let Entered::Connection { connection, .. } = route.steps[0].entered else {
        panic!("entered by gate");
    };
    // Under the ID the map view lists it by, whichever entry is asked for.
    assert_eq!(connection.id, twin.id);
    for entry in state.connections.keys() {
        assert_eq!(connection.id, listed_as(&state, *entry));
    }
    assert_eq!(connection.mass, Some(report(MassState::Reduced, NOW)));
}

// 3
#[test]
fn an_eol_report_brings_back_a_connection_past_its_estimated_expiry() {
    let expired = first_seen(hole(A, B), hours_ago(30));
    let settings = RouteSettings::default();
    assert_eq!(use_of(expired.clone(), &settings), "never");
    let reported = eol(expired, EolStage::Eol4h, hours_ago(1));
    assert_eq!(use_of(reported, &settings), "main");
}

// 4
#[test]
fn a_connection_of_unknown_type_is_used_until_48_hours_after_it_was_first_seen() {
    let settings = RouteSettings::default();
    let unknown = typed(hole(A, B), None);
    let just_under = first_seen(unknown.clone(), Timestamp(hours_ago(48).0 + 1));
    assert_eq!(use_of(just_under, &settings), "main");
    let at_48_hours = first_seen(unknown.clone(), hours_ago(48));
    assert_eq!(use_of(at_48_hours, &settings), "never");

    // A K162, or a type static data doesn't know, says nothing either.
    for code in ["K162", "X999"] {
        let old = first_seen(typed(hole(A, B), Some(code)), hours_ago(47));
        assert_eq!(use_of(old, &settings), "main", "{code}");
    }
    // A report says how long it has left, whatever its age.
    let reported = eol(
        first_seen(unknown, hours_ago(60)),
        EolStage::Eol4h,
        hours_ago(1),
    );
    assert_eq!(use_of(reported, &settings), "main");
}

// 5
#[test]
fn the_settings_say_which_end_of_life_stages_routes_count_on() {
    let reported = |stage| eol(hole(A, B), stage, NOW);
    let estimated = |hours| first_seen(hole(A, B), hours_ago(hours));
    for (stages, eol_4h, eol_1h) in [
        (None, "doubtful", "doubtful"),
        (Some(EolStage::Eol4h), "main", "doubtful"),
        (Some(EolStage::Eol1h), "main", "main"),
    ] {
        let settings = RouteSettings {
            eol: stages,
            ..RouteSettings::default()
        };
        let used = |c| use_of(c, &settings);
        assert_eq!(used(hole(A, B)), "main", "{stages:?}, fresh");
        assert_eq!(used(reported(EolStage::Eol4h)), eol_4h, "{stages:?}");
        assert_eq!(used(estimated(20)), eol_4h, "{stages:?}, estimated");
        assert_eq!(used(reported(EolStage::Eol1h)), eol_1h, "{stages:?}");
        assert_eq!(used(estimated(23)), eol_1h, "{stages:?}, estimated");
    }
}

// 6
#[test]
fn the_settings_say_which_mass_states_routes_count_on() {
    for (states, reduced, critical) in [
        (None, "doubtful", "doubtful"),
        (Some(MassState::Reduced), "main", "doubtful"),
        (Some(MassState::Critical), "main", "main"),
    ] {
        let settings = RouteSettings {
            mass: states,
            ..RouteSettings::default()
        };
        let used = |state| use_of(mass(hole(A, B), state), &settings);
        assert_eq!(use_of(hole(A, B), &settings), "main", "{states:?}");
        assert_eq!(used(MassState::Reduced), reduced, "{states:?}");
        assert_eq!(used(MassState::Critical), critical, "{states:?}");
    }
}

// 7
#[test]
fn a_hole_too_small_is_never_used_and_one_of_unknown_size_is_doubtful() {
    // Between two C5s only an H296 fits, which is XL.
    let world = World {
        classes: [A, B].map(|s| (s, TargetClass::Wormhole(5))).into(),
        ..World::default()
    };
    let unknown = typed(hole(A, B), None);
    let set_by_hand = |size| Connection {
        size: Some(size),
        ..unknown.clone()
    };
    let used = |world, connection, smallest_hole| {
        let settings = RouteSettings {
            smallest_hole,
            ..RouteSettings::default()
        };
        use_in(world, map([connection]), &settings, A, B)
    };
    let no_classes = World::default();
    let of_type = |code| typed(hole(A, B), Some(code));

    let l = Some(Size::L);
    assert_eq!(used(&no_classes, of_type("Z971"), l), "never", "M");
    assert_eq!(used(&no_classes, of_type("D845"), l), "main", "L");
    assert_eq!(used(&no_classes, unknown.clone(), l), "doubtful");
    assert_eq!(used(&world, unknown.clone(), l), "main", "inferred XL");
    assert_eq!(used(&no_classes, set_by_hand(Size::M), l), "never");
    assert_eq!(used(&no_classes, set_by_hand(Size::L), l), "main");

    // On "any", size plays no part.
    assert_eq!(used(&no_classes, of_type("Z971"), None), "main");
    assert_eq!(used(&no_classes, unknown.clone(), None), "main");
}

// C5
#[test]
fn an_imported_connection_and_one_with_a_conflicting_claim_count_like_any_other() {
    let imported = Connection {
        source: Some("eve-scout/1".into()),
        ..hole(A, B)
    };
    assert_eq!(use_of(imported, &RouteSettings::default()), "main");

    // Both claim ABC-123 in A, so one of the two must be wrong.
    let claims = |to| {
        let mut c = hole(A, to);
        c.low_wormhole.sig_id = Some(SigId::parse("ABC-123").unwrap());
        founded(c, "ABC-123")
    };
    let state = map([claims(B), claims(C)]);
    let routes = from_a(&World::default(), &state);
    assert_eq!(text(routes.to(B).main), "A~B");
    assert_eq!(text(routes.to(C).main), "A~C");
}

// 8
#[test]
fn a_system_counts_by_its_unrounded_security_and_never_by_its_class() {
    for (security, counts_as) in [
        (0.45, Security::High),
        (0.44, Security::Low),
        (0.01, Security::Low),
        (0.0, Security::Null),
        (-0.99, Security::Null),
    ] {
        let mut world = gates(&[(A, B)]).with(security, &[B]);
        for class in [None, Some(TargetClass::HighSec), Some(TargetClass::Thera)] {
            world.classes = class.map(|class| (B, class)).into_iter().collect();
            let routes = from_a(&world, &map([]));
            let route = routes.to(B).main.unwrap();
            assert_eq!(route.steps[0].security, counts_as, "{security}, {class:?}");
        }
    }
}

// 9
#[test]
fn safer_takes_many_high_sec_jumps_over_a_few_through_j_space() {
    // A ~ B ~ C - D through J-space, or 12 jumps through high-sec.
    let world = gates(&[(C, D)])
        .and_line(A, D, 12, 100)
        .with(-0.99, &[B, C]);
    let state = map([hole(A, B), hole(B, C)]);
    let jumps = |preference| by(preference, &world, &state).to(D).main.unwrap().jumps();

    assert_eq!(jumps(Preference::Safer), 12);
    assert_eq!(jumps(Preference::Shorter), 3);
}

// 10
#[test]
fn under_safer_two_low_sec_systems_weigh_as_much_as_one_null_sec() {
    // A-B-C-D has two low-sec systems, A-E-F-D one null-sec.
    let world = gates(&[(A, B), (B, C), (C, D), (A, E), (E, F), (F, D)])
        .with(LOW, &[B, C])
        .with(NULL, &[E]);
    let tied = by(Preference::Safer, &world, &map([]));
    assert_eq!(both(&tied, D), ["A-B-C-D", "none"], "the lower system ID");

    // The same tie, but the first way now takes a connection.
    let world = gates(&[(B, C), (C, D), (A, E), (E, F), (F, D)])
        .with(LOW, &[B, C])
        .with(NULL, &[E]);
    let tied = by(Preference::Safer, &world, &map([hole(A, B)]));
    assert_eq!(both(&tied, D), ["A-E-F-D", "none"], "fewer connections");
}

// 11
#[test]
fn unwanted_systems_are_never_refused() {
    let world = gates(&[(A, B), (B, C)]).with(NULL, &[B, C]);
    for preference in PREFERENCES {
        let routes = by(preference, &world, &map([]));
        assert_eq!(both(&routes, C), ["A-B-C", "none"], "{preference:?}");
    }
}

// 12
#[test]
fn less_secure_goes_through_low_sec_even_if_it_is_longer() {
    // To D: through B in high-sec, through C in null-sec, or through E and F
    // in low-sec.
    let world = gates(&[(A, B), (B, D), (A, C), (C, D), (A, E), (E, F), (F, D)])
        .with(NULL, &[C])
        .with(LOW, &[D, E, F]);
    let route = |preference| both(&by(preference, &world, &map([])), D);

    assert_eq!(route(Preference::LessSecure), ["A-E-F-D", "none"]);
    assert_eq!(route(Preference::Safer), ["A-B-D", "none"]);
}

// 13
#[test]
fn the_start_is_0_jumps_away_on_the_map_or_not() {
    let world = gates(&[(A, B)]);
    for state in [map([]), map([hole(A, C)])] {
        for preference in PREFERENCES {
            let routes = by(preference, &world, &state);
            assert_eq!(routes.to(A).main.unwrap().jumps(), 0);
            assert_eq!(both(&routes, A), ["A", "none"]);
        }
    }
}

// R3
#[test]
fn a_system_nothing_leads_to_has_no_route() {
    let routes = from_a(&gates(&[(A, B), (C, D)]), &map([]));
    assert_eq!(both(&routes, C), ["none", "none"]);
}

// 18
#[test]
fn a_shorter_way_through_a_doubtful_connection_is_the_second_route() {
    let world = gates(&[(A, B), (C, D)]).and_line(A, D, 30, 100);
    let routes = from_a(&world, &map([doubtful(B, C)]));

    let found = routes.to(D);

    assert_eq!(found.main.unwrap().jumps(), 30);
    assert_eq!(text(found.doubtful), "A-B?C-D");
}

// 19
#[test]
fn a_doubtful_route_no_better_by_the_preference_is_not_shown() {
    let world = gates(&[(A, B), (B, D), (C, D)]);
    for preference in PREFERENCES {
        let routes = by(preference, &world, &map([doubtful(A, C)]));
        assert_eq!(both(&routes, D), ["A-B-D", "none"], "{preference:?}");
    }

    // Safer is only a tie-break under Shorter, so it makes no second route.
    let world = world.with(NULL, &[B]);
    let state = map([doubtful(A, C)]);
    let routes = by(Preference::Shorter, &world, &state);
    assert_eq!(both(&routes, D), ["A-B-D", "none"]);
    let routes = by(Preference::Safer, &world, &state);
    assert_eq!(both(&routes, D), ["A-B-D", "A?C-D"]);
}

// 20
#[test]
fn under_safer_the_second_route_can_be_the_longer_one() {
    // A-B-D enters low-sec; A?C-E-D doesn't.
    let world = gates(&[(A, B), (B, D), (C, E), (E, D)]).with(LOW, &[B]);
    let routes = by(Preference::Safer, &world, &map([doubtful(A, C)]));
    assert_eq!(both(&routes, D), ["A-B-D", "A?C-E-D"]);
}

// 21
#[test]
fn a_destination_reached_only_through_a_doubtful_connection_has_only_the_second_route() {
    let world = gates(&[(B, C)]);
    let routes = from_a(&world, &map([doubtful(A, B)]));
    assert_eq!(both(&routes, C), ["none", "A?B-C"]);
}

// 22
#[test]
fn under_shorter_the_safer_of_two_equally_short_routes_wins() {
    for (low, route) in [(B, "A-C-D"), (C, "A-B-D")] {
        let world = gates(&[(A, B), (B, D), (A, C), (C, D)]).with(LOW, &[low]);
        assert_eq!(both(&from_a(&world, &map([])), D), [route, "none"]);
    }
}

// 23
#[test]
fn equal_routes_go_by_doubtful_connections_then_connections_then_system_id() {
    // Fewest connections: by gate through C, though B's ID is lower.
    let world = gates(&[(B, D), (A, C), (C, D)]);
    let routes = from_a(&world, &map([hole(A, B)]));
    assert_eq!(both(&routes, D), ["A-C-D", "none"]);

    // Fewest doubtful ones, before fewest connections: both ways are through
    // the doubtful connection A?B, and then B-C?D or B~E~D.
    let state = map([doubtful(A, B), doubtful(C, D), hole(B, E), hole(E, D)]);
    let routes = from_a(&gates(&[(B, C)]), &state);
    assert_eq!(both(&routes, D), ["none", "A?B~E~D"]);

    // Equal in everything: the lower system ID.
    let world = gates(&[(A, C), (C, D), (A, B), (B, D)]);
    assert_eq!(both(&from_a(&world, &map([])), D), ["A-B-D", "none"]);
}

// 26
#[test]
fn a_chain_with_no_gates_near_has_routes_over_connections_only() {
    let world = World::default().with(-0.99, &[A, B, C, D]);
    let state = map([hole(A, B), hole(B, C), hole(C, D)]);
    for preference in PREFERENCES {
        let routes = by(preference, &world, &state);
        assert_eq!(both(&routes, D), ["A~B~C~D", "none"], "{preference:?}");
    }
}

// 14
#[test]
fn no_route_passes_through_zarzakh() {
    let world = gates(&[(A, ZARZAKH), (ZARZAKH, D), (A, B), (B, C), (C, D)]);
    let cut_off = gates(&[(A, ZARZAKH), (ZARZAKH, D)]);
    for preference in PREFERENCES {
        let routes = by(preference, &world, &map([]));
        assert_eq!(both(&routes, D), ["A-B-C-D", "none"], "{preference:?}");
        let routes = by(preference, &cut_off, &map([]));
        assert_eq!(both(&routes, D), ["none", "none"], "{preference:?}");
    }
}

// 15
#[test]
fn zarzakh_can_be_the_start_by_any_gate_or_the_destination() {
    let world = gates(&[(A, ZARZAKH), (ZARZAKH, D)]);
    let settings = RouteSettings::default();
    let state = map([hole(ZARZAKH, B)]);
    let from_zarzakh = Routes::find(&state, &world, &settings, ZARZAKH, NOW);
    for (to, route, notes) in [
        (A, "(Zarzakh)-A", vec![Note::GateLock]),
        (D, "(Zarzakh)-D", vec![Note::GateLock]),
        // The lock doesn't matter through a connection.
        (B, "(Zarzakh)~B", vec![]),
        (ZARZAKH, "(Zarzakh)", vec![]),
    ] {
        assert_eq!(both(&from_zarzakh, to), [route, "none"]);
        assert_eq!(from_zarzakh.to(to).main.unwrap().notes(), notes, "{route}");
    }

    let to_zarzakh = from_a(&world, &map([])).to(ZARZAKH).main.map(|r| r.notes());
    assert_eq!(to_zarzakh, Some(vec![]));
}

// 16
#[test]
fn a_pochven_home_system_is_entered_by_gate_only_as_the_destination() {
    let homes = [KINO, SystemId(30_002_702), SystemId(30_003_504)];
    for home in homes {
        let world = gates(&[(A, home), (home, D), (A, B), (B, C), (C, D)]);
        let routes = from_a(&world, &map([]));

        assert_eq!(both(&routes, D), ["A-B-C-D", "none"], "{home}");
        assert_eq!(routes.to(D).main.unwrap().notes(), []);
        let route = routes.to(home).main.unwrap();
        assert_eq!(route.jumps(), 1);
        assert_eq!(route.notes(), [Note::PochvenStanding(home)]);
    }
}

// 17
#[test]
fn a_pochven_home_system_entered_through_a_connection_can_be_left_by_gate() {
    let world = gates(&[(KINO, D)]);
    let routes = from_a(&world, &map([hole(A, KINO)]));
    assert_eq!(both(&routes, D), ["A~(Kino)-D", "none"]);
    assert_eq!(routes.to(D).main.unwrap().notes(), []);
    assert_eq!(routes.to(KINO).main.unwrap().notes(), []);

    // Even where entering it by gate is the shorter way to it.
    let world = gates(&[(A, KINO), (KINO, D), (A, B)]);
    let routes = from_a(&world, &map([hole(B, KINO)]));
    assert_eq!(both(&routes, KINO), ["A-(Kino)", "none"]);
    assert_eq!(both(&routes, D), ["A-B~(Kino)-D", "none"]);

    // As the start it is left by gate too.
    let from_kino = Routes::find(&map([]), &world, &RouteSettings::default(), KINO, NOW);
    assert_eq!(both(&from_kino, D), ["(Kino)-D", "none"]);
    assert_eq!(both(&from_kino, KINO), ["(Kino)", "none"]);
}

// 24
#[test]
fn of_several_connections_between_two_systems_the_route_names_the_best() {
    let best = |one: Connection, other: Connection| {
        let routes = from_a(&World::default(), &map([one, other]));
        let found = routes.to(B);
        let route = found.main.or(found.doubtful).unwrap();
        assert_eq!(route.jumps(), 1);
        let Entered::Connection { connection, .. } = route.steps[0].entered else {
            panic!("entered by gate");
        };
        connection.id.founding_signature().unwrap().sig_id
    };
    let first = |c| founded(c, "ABC-123");
    let second = |c| founded(c, "XYZ-789");
    let sig = |sig| SigId::parse(sig).unwrap();
    let old = |hours, c| first_seen(c, hours_ago(hours));
    let reduced = |c| mass(c, MassState::Reduced);
    let critical = |c| mass(c, MassState::Critical);
    let ab = || hole(A, B);

    for (why, worse, better) in [
        (
            "one that isn't doubtful, whatever its mass",
            eol(ab(), EolStage::Eol1h, NOW),
            reduced(ab()),
        ),
        ("the better mass state", reduced(ab()), old(10, ab())),
        (
            "the better mass state of two doubtful ones",
            critical(ab()),
            reduced(eol(ab(), EolStage::Eol1h, NOW)),
        ),
        ("the one that lasts longest", old(10, ab()), old(5, ab())),
        (
            "one of unknown type, which lasts 48 hours",
            ab(),
            old(5, typed(ab(), None)),
        ),
    ] {
        let one = best(first(worse.clone()), second(better.clone()));
        assert_eq!(one, sig("XYZ-789"), "{why}");
        let other = best(first(better), second(worse));
        assert_eq!(other, sig("ABC-123"), "{why}");
    }
    // Equal in everything.
    assert_eq!(best(first(ab()), second(ab())), sig("ABC-123"));
}

// 25
#[test]
fn the_same_input_always_gives_the_same_routes() {
    // A square of 5 by 5 systems, every other row joined by connections, so
    // that many routes between two corners tie.
    let mut world = World::default();
    let mut connections = Vec::new();
    for id in 1..=25 {
        if id % 5 != 0 && id / 5 % 2 == 0 {
            world.gates.push((SystemId(id), SystemId(id + 1)));
        } else if id % 5 != 0 {
            connections.push(hole(SystemId(id), SystemId(id + 1)));
        }
        if id <= 20 {
            world.gates.push((SystemId(id), SystemId(id + 5)));
        }
    }
    let all = |world: &World, connections: Vec<Connection>| {
        let routes = from_a(world, &map(connections));
        (1..=25)
            .map(|id| both(&routes, SystemId(id)))
            .collect::<Vec<_>>()
    };
    let expected = all(&world, connections.clone());
    for _ in 0..10 {
        assert_eq!(all(&world, connections.clone()), expected);
    }
    connections.reverse();
    world.gates.reverse();
    assert_eq!(all(&world, connections), expected);
}

// Asked once a second, so that routes change with time alone (S5).
#[test]
fn whether_a_connections_standing_differs_later_is_known_without_a_new_search() {
    let hours_on = |hours: i64| Timestamp(NOW.0 + hours * HOUR);
    // The hours after which its standing is another one than at the search.
    let differs = |connection: Connection, settings: &RouteSettings| {
        // Not even near the start.
        let routes = Routes::find(&map([connection]), &World::default(), settings, C, NOW);
        (0..=50)
            .filter(|&hours| routes.standing_differs_at(hours_on(hours)))
            .min()
    };
    let default = RouteSettings::default();
    let every_stage = RouteSettings {
        eol: Some(EolStage::Eol1h),
        ..default
    };
    let no_stage = RouteSettings {
        eol: None,
        ..default
    };
    let from_l = RouteSettings {
        smallest_hole: Some(Size::L),
        ..default
    };

    // One that lives 24 hours reaches EOL 4h, EOL 1h and expires.
    assert_eq!(differs(hole(A, B), &no_stage), Some(20));
    assert_eq!(differs(hole(A, B), &default), Some(23));
    assert_eq!(differs(hole(A, B), &every_stage), Some(24));
    // Of unknown type.
    assert_eq!(differs(typed(hole(A, B), None), &default), Some(48));
    // Doubtful already, so EOL 1h changes nothing.
    assert_eq!(differs(doubtful(A, B), &default), Some(24));
    // Never used at any time.
    assert_eq!(differs(collapsed(hole(A, B)), &default), None);
    assert_eq!(differs(typed(hole(A, B), Some("Z971")), &from_l), None);
    assert_eq!(
        differs(first_seen(hole(A, B), hours_ago(30)), &default),
        None
    );
}
