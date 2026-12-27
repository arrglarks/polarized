//! The settings routes are chosen by (L13): they apply at once and are kept,
//! and only what the user chose is.

use super::*;
use polarized_app::topic::{
    EolStage, Installation, RouteEol, RouteMass, RouteSettings, Size, SmallestHole,
};
use serde_json::{Value, json};

/// The settings in installation `name`'s `installation.json`.
fn stored(world: &World, name: &str) -> Value {
    let file = std::fs::read(world.dir(name).join("installation.json")).unwrap();
    serde_json::from_slice::<Value>(&file).unwrap()["settings"].take()
}

/// The main route to the only destination on the list, once the topic is for
/// `preference`.
async fn route_by(shell: &Shell<Recorder>, preference: RoutePreference) -> RouteCounts {
    let topic = pushed(shell, &format!("{preference:?} routes"), |d| {
        d.preference == preference
    })
    .await;
    topic.list[0].main.unwrap()
}

// 45
#[tokio::test]
async fn another_preference_brings_new_routes_at_once_and_is_kept() {
    let world = World::new().await;
    let shell = world.open("a").await;
    let map = map(&shell, "Chain", &[AMARR]).await;
    // Two jumps through J-space, or many more through high-sec alone.
    shell.connect(map.clone(), JITA, J123555).await.unwrap();
    shell.connect(map.clone(), J123555, AMARR).await.unwrap();
    shell.select_system(map, Some(JITA)).await.unwrap();
    let through_j_space = |d: &Destinations| lines(d) == [("Amarr", Some(2), None)];
    let topic = pushed(&shell, "the short way", through_j_space).await;
    assert_eq!(topic.preference, RoutePreference::Shorter);
    assert_eq!(stored(&world, "a").get("route_preference"), None);
    let view = shell.get_active_map_view().await.unwrap();

    (shell.set_route_preference(RoutePreference::Safer))
        .await
        .unwrap();
    let installation = shell.sink().last::<Installation>().unwrap();
    assert_eq!(installation.routes.preference, RoutePreference::Safer);
    let safer = route_by(&shell, RoutePreference::Safer).await;
    assert!(safer.jumps > 11, "{safer:?}");
    assert_eq!(safer.high_sec, safer.jumps);

    (shell.set_route_preference(RoutePreference::LessSecure))
        .await
        .unwrap();
    let less_secure = route_by(&shell, RoutePreference::LessSecure).await;
    assert_eq!((less_secure.jumps, less_secure.j_space), (2, 1));
    assert_eq!(shell.get_active_map_view().await.unwrap(), view);
    shell.shutdown().await;
    drop(shell);

    assert_eq!(stored(&world, "a")["route_preference"], "less_secure");
    let shell = world.open("a").await;
    let routes = shell.get_installation().routes;
    assert_eq!(routes.preference, RoutePreference::LessSecure);
    let topic = shell.get_destinations();
    assert_eq!(topic.preference, RoutePreference::LessSecure);
    shell.shutdown().await;
}

/// Waits until the list has exactly these `lines`.
async fn shows(shell: &Shell<Recorder>, what: &str, expected: &[(&str, Option<u32>, Option<u32>)]) {
    pushed(shell, what, |d| lines(d).as_slice() == expected).await;
}

/// The settings for routes, as last pushed in the `installation` topic.
fn routes(shell: &Shell<Recorder>) -> RouteSettings {
    shell.sink().last::<Installation>().unwrap().routes
}

/// A map open at Tama with these homes, each a connection away from it.
async fn around_tama(shell: &Shell<Recorder>, homes: &[u32]) -> UiMapId {
    let map = map(shell, "Around Tama", homes).await;
    for &home in homes {
        shell.connect(map.clone(), TAMA, home).await.unwrap();
    }
    shell.select_system(map.clone(), Some(TAMA)).await.unwrap();
    map
}

// 45
#[tokio::test]
async fn end_of_life_stages_move_between_the_counts_at_once_and_the_setting_is_kept() {
    let world = World::new().await;
    let shell = world.open("a").await;
    let map = around_tama(&shell, &[J105443, J111613, J123555]).await;
    for (home, stage) in [(J111613, EolStage::Eol4h), (J123555, EolStage::Eol1h)] {
        (shell.report_eol(map.clone(), connection(TAMA, home), stage))
            .await
            .unwrap();
    }
    let up_to_4h = [
        ("J105443", Some(1), None),
        ("J111613", Some(1), None),
        ("J123555", None, Some(1)),
    ];
    shows(&shell, "EOL 4h as the default", &up_to_4h).await;
    assert_eq!(routes(&shell).eol, RouteEol::Eol4h);
    assert_eq!(stored(&world, "a").get("route_eol"), None);
    let view = shell.get_active_map_view().await.unwrap();

    shell.set_route_eol(RouteEol::Eol1h).await.unwrap();
    assert_eq!(routes(&shell).eol, RouteEol::Eol1h);
    let both = up_to_4h.map(|(name, ..)| (name, Some(1), None));
    shows(&shell, "both stages", &both).await;

    shell.set_route_eol(RouteEol::None).await.unwrap();
    assert_eq!(routes(&shell).eol, RouteEol::None);
    let neither = [
        ("J105443", Some(1), None),
        ("J111613", None, Some(1)),
        ("J123555", None, Some(1)),
    ];
    shows(&shell, "neither stage", &neither).await;
    assert_eq!(shell.get_active_map_view().await.unwrap(), view);
    shell.shutdown().await;
    drop(shell);

    let kept = stored(&world, "a");
    assert_eq!(kept["route_eol"], "none");
    for other in ["route_preference", "route_mass", "route_smallest_hole"] {
        assert_eq!(kept.get(other), None, "{other} was never chosen");
    }
    let shell = world.open("a").await;
    assert_eq!(shell.get_installation().routes.eol, RouteEol::None);
    shell.shutdown().await;
}

// 45
#[tokio::test]
async fn mass_states_move_between_the_counts_at_once_and_the_setting_is_kept() {
    let world = World::new().await;
    let shell = world.open("a").await;
    let map = around_tama(&shell, &[J105443, J111613, J123555]).await;
    for (home, mass) in [
        (J111613, MassState::Reduced),
        (J123555, MassState::Critical),
    ] {
        (shell.report_mass(map.clone(), connection(TAMA, home), mass))
            .await
            .unwrap();
    }
    let reduced = [
        ("J105443", Some(1), None),
        ("J111613", Some(1), None),
        ("J123555", None, Some(1)),
    ];
    shows(&shell, "reduced as the default", &reduced).await;
    assert_eq!(routes(&shell).mass, RouteMass::Reduced);
    assert_eq!(stored(&world, "a").get("route_mass"), None);
    let view = shell.get_active_map_view().await.unwrap();

    shell.set_route_mass(RouteMass::None).await.unwrap();
    assert_eq!(routes(&shell).mass, RouteMass::None);
    let neither = [
        ("J105443", Some(1), None),
        ("J111613", None, Some(1)),
        ("J123555", None, Some(1)),
    ];
    shows(&shell, "neither state", &neither).await;

    shell.set_route_mass(RouteMass::Critical).await.unwrap();
    assert_eq!(routes(&shell).mass, RouteMass::Critical);
    let both = reduced.map(|(name, ..)| (name, Some(1), None));
    shows(&shell, "both states", &both).await;
    assert_eq!(shell.get_active_map_view().await.unwrap(), view);
    shell.shutdown().await;
    drop(shell);

    let kept = stored(&world, "a");
    assert_eq!(kept["route_mass"], "critical");
    for other in ["route_preference", "route_eol", "route_smallest_hole"] {
        assert_eq!(kept.get(other), None, "{other} was never chosen");
    }
    let shell = world.open("a").await;
    assert_eq!(shell.get_installation().routes.mass, RouteMass::Critical);
    shell.shutdown().await;
}

// 45
#[tokio::test]
async fn holes_too_small_leave_the_list_at_once_and_the_setting_is_kept() {
    let world = World::new().await;
    let shell = world.open("a").await;
    // From low-sec every hole to a C1 is M; the one to J123555 could be of
    // several sizes.
    let homes = [J105443, J111613, J123555, J150625];
    let map = around_tama(&shell, &homes).await;
    for (home, size) in [(J111613, Size::Xl), (J150625, Size::L)] {
        (shell.set_connection_size(map.clone(), connection(TAMA, home), Some(size)))
            .await
            .unwrap();
    }
    let any = ["J105443", "J111613", "J123555", "J150625"].map(|name| (name, Some(1), None));
    shows(&shell, "any size as the default", &any).await;
    assert_eq!(routes(&shell).smallest_hole, SmallestHole::Any);
    assert_eq!(stored(&world, "a").get("route_smallest_hole"), None);
    let view = shell.get_active_map_view().await.unwrap();

    for (smallest, expected) in [
        (
            SmallestHole::M,
            [
                ("J105443", Some(1), None),
                ("J111613", Some(1), None),
                ("J150625", Some(1), None),
                ("J123555", None, Some(1)),
            ],
        ),
        (
            SmallestHole::Xl,
            [
                ("J111613", Some(1), None),
                ("J123555", None, Some(1)),
                ("J105443", None, None),
                ("J150625", None, None),
            ],
        ),
        (SmallestHole::Any, any),
        (
            SmallestHole::L,
            [
                ("J111613", Some(1), None),
                ("J150625", Some(1), None),
                ("J123555", None, Some(1)),
                ("J105443", None, None),
            ],
        ),
    ] {
        shell.set_smallest_route_hole(smallest).await.unwrap();
        assert_eq!(routes(&shell).smallest_hole, smallest);
        shows(&shell, &format!("holes from {smallest:?}"), &expected).await;
    }
    assert_eq!(shell.get_active_map_view().await.unwrap(), view);
    shell.shutdown().await;
    drop(shell);

    let kept = stored(&world, "a");
    assert_eq!(kept["route_smallest_hole"], "l");
    for other in ["route_preference", "route_eol", "route_mass"] {
        assert_eq!(kept.get(other), None, "{other} was never chosen");
    }
    let shell = world.open("a").await;
    let kept = shell.get_installation().routes.smallest_hole;
    assert_eq!(kept, SmallestHole::L);
    shell.shutdown().await;
}

// 51
#[tokio::test]
async fn settings_without_a_known_choice_open_with_the_defaults() {
    let world = World::new().await;
    for (name, settings) in [
        ("older", json!({ "update_check_off": true })),
        (
            "later",
            json!({
                "update_check_off": true,
                "route_preference": "scenic",
                "route_eol": "eol15m",
                "route_mass": 3,
                "route_smallest_hole": "s",
            }),
        ),
    ] {
        std::fs::create_dir_all(world.dir(name)).unwrap();
        let file = json!({ "format_version": 1, "characters": [], "settings": settings });
        let path = world.dir(name).join("installation.json");
        std::fs::write(path, file.to_string()).unwrap();

        let shell = world.open(name).await;

        let installation = shell.get_installation();
        let defaults = RouteSettings {
            preference: RoutePreference::Shorter,
            eol: RouteEol::Eol4h,
            mass: RouteMass::Reduced,
            smallest_hole: SmallestHole::Any,
        };
        assert_eq!(installation.routes, defaults, "{name}");
        let preference = shell.get_destinations().preference;
        assert_eq!(preference, RoutePreference::Shorter);
        assert!(!installation.updates.check, "{name}: the rest is read");
        // A default isn't written when something else is.
        shell.set_update_check(true).await.unwrap();
        let kept = stored(&world, name);
        for setting in [
            "route_preference",
            "route_eol",
            "route_mass",
            "route_smallest_hole",
        ] {
            assert_eq!(kept.get(setting), None, "{name}: {setting}");
        }
        shell.shutdown().await;
    }
}
