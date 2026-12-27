//! `core`'s routes over the bundled stargates (spec #614): Zarzakh, Pochven
//! and one long route. The rules themselves are tested in `core`, on small
//! made-up gate graphs. The scenario numbers are the spec's.

use polarized_core::{
    ActorId, Connection, Entered, MapDocument, MapId, MapName, MapState, Note, Preference,
    RouteSettings, Routes, Security, SystemId, Timestamp,
};
use polarized_sde::Sde;

const JITA: SystemId = SystemId(30_000_142);
const AMARR: SystemId = SystemId(30_002_187);
const TURNUR: SystemId = SystemId(30_002_086);
const ZARZAKH: SystemId = SystemId(30_100_000);
const KINO: SystemId = SystemId(30_001_372);
const NALVULA: SystemId = SystemId(30_001_445);
const J111613: SystemId = SystemId(31_002_318);

const NOW: Timestamp = Timestamp(1_800_000_000_000);

const PREFERENCES: [Preference; 3] = [
    Preference::Shorter,
    Preference::Safer,
    Preference::LessSecure,
];

/// A map with fresh connections between these systems.
fn map(connections: &[(SystemId, SystemId)]) -> MapState {
    let name = MapName::new("Chain".into()).unwrap();
    let mut state = MapDocument::create(MapId([1; 16]), name, ActorId(vec![1; 16]))
        .state()
        .unwrap();
    for &(a, b) in connections {
        let connection = Connection::new(a, b, NOW).unwrap();
        state.connections.insert(connection.id, connection);
    }
    state
}

fn find(start: SystemId, preference: Preference, state: &MapState) -> Routes {
    let settings = RouteSettings {
        preference,
        ..RouteSettings::default()
    };
    Routes::find(state, Sde::embedded(), &settings, start, NOW)
}

/// The system called `name`.
fn system(name: &str) -> SystemId {
    Sde::embedded().systems_named(name)[0].id
}

/// The systems the main route from `start` to `to` enters.
fn entered(start: SystemId, to: SystemId, preference: Preference) -> Vec<SystemId> {
    let routes = find(start, preference, &map(&[]));
    let main = routes.to(to).main.unwrap();
    main.steps.iter().map(|step| step.system).collect()
}

// The figures are from a search of the same data file written apart from
// this one, in Python.
#[test]
fn a_long_route_is_as_good_as_another_program_finds_it() {
    let staging = system("1DQ1-A");
    for (to, preference, jumps, unwanted) in [
        (AMARR, Preference::Shorter, 11, None),
        (AMARR, Preference::Safer, 34, Some(0)),
        (AMARR, Preference::LessSecure, 40, Some(6)),
        (staging, Preference::Shorter, 42, None),
        (staging, Preference::Safer, 69, Some(34)),
        (staging, Preference::LessSecure, 67, Some(26)),
    ] {
        let routes = find(JITA, preference, &map(&[]));
        let route = routes.to(to).main.unwrap();
        let count = |security| {
            let of_it = route.steps.iter().filter(|s| s.security == security);
            of_it.count()
        };
        let null = 2 * count(Security::Null);
        let found = match preference {
            Preference::Shorter => None,
            Preference::Safer => Some(count(Security::Low) + null),
            Preference::LessSecure => Some(count(Security::High) + null),
        };
        assert_eq!((route.jumps(), found), (jumps, unwanted), "{preference:?}");
    }
}

// 14: Turnur and Alsavoinon are 2 jumps apart through Zarzakh.
#[test]
fn no_route_between_two_of_zarzakhs_neighbours_crosses_it() {
    let alsavoinon = system("Alsavoinon");
    for preference in PREFERENCES {
        let route = entered(TURNUR, alsavoinon, preference);
        assert!(!route.contains(&ZARZAKH), "{preference:?}");
    }
    let shortest = entered(TURNUR, alsavoinon, Preference::Shorter);
    assert_eq!(shortest.len(), 18);
}

// 15
#[test]
fn zarzakh_is_the_start_or_the_destination() {
    let state = map(&[]);
    let from = find(ZARZAKH, Preference::Shorter, &state);
    let from = from.to(JITA).main.unwrap();
    assert_eq!(from.jumps(), 13);
    assert_eq!(from.notes(), [Note::GateLock]);
    for neighbour in ["G-0Q86", "Alsavoinon", "H-PA29", "Turnur"] {
        assert_eq!(
            entered(ZARZAKH, system(neighbour), Preference::Shorter).len(),
            1,
            "{neighbour}"
        );
    }

    let to = find(JITA, Preference::Shorter, &state);
    let to = to.to(ZARZAKH).main.unwrap();
    assert_eq!(to.jumps(), 13);
    assert_eq!(to.notes(), []);
}

// 16, 17
#[test]
fn a_pochven_home_system_needs_standing_only_by_gate() {
    // J111613 leads to Nalvula, next to Kino.
    let state = map(&[(J111613, NALVULA)]);
    let routes = find(J111613, Preference::Shorter, &state);
    let kino = routes.to(KINO).main.unwrap();
    assert_eq!(kino.jumps(), 2);
    assert_eq!(kino.notes(), [Note::PochvenStanding(KINO)]);

    // J111613 leads to Kino itself.
    let state = map(&[(J111613, KINO)]);
    let routes = find(J111613, Preference::Shorter, &state);
    assert_eq!(routes.to(KINO).main.unwrap().notes(), []);
    let nalvula = routes.to(NALVULA).main.unwrap();
    assert_eq!(nalvula.jumps(), 2);
    assert_eq!(nalvula.steps[1].entered, Entered::Gate);
    assert_eq!(nalvula.notes(), []);
}

#[test]
fn all_of_pochven_is_reached_without_passing_a_home_system() {
    let state = map(&[(J111613, NALVULA)]);
    let routes = find(J111613, Preference::Shorter, &state);
    let homes = ["Kino", "Archee", "Niarja"].map(system);
    let pochven = Sde::embedded()
        .systems()
        .iter()
        .filter(|s| s.class == Some(polarized_core::TargetClass::Pochven));
    let mut reached = 0;
    for to in pochven {
        let route = routes.to(to.id).main.unwrap();
        let (_, passed) = route.steps.split_last().unwrap();
        assert!(passed.iter().all(|step| !homes.contains(&step.system)));
        reached += 1;
    }
    assert_eq!(reached, 27);
    // No stargate leaves Pochven.
    assert_eq!(routes.to(JITA).main, None);
}
