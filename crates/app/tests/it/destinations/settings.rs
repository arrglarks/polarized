//! The settings routes are chosen by (L13): they apply at once and are kept,
//! and only what the user chose is.

use super::*;
use polarized_app::topic::Installation;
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

// 51
#[tokio::test]
async fn settings_without_a_known_choice_open_with_the_defaults() {
    let world = World::new().await;
    for (name, settings) in [
        ("older", json!({ "update_check_off": true })),
        (
            "later",
            json!({ "update_check_off": true, "route_preference": "scenic" }),
        ),
    ] {
        std::fs::create_dir_all(world.dir(name)).unwrap();
        let file = json!({ "format_version": 1, "characters": [], "settings": settings });
        let path = world.dir(name).join("installation.json");
        std::fs::write(path, file.to_string()).unwrap();

        let shell = world.open(name).await;

        let installation = shell.get_installation();
        assert_eq!(installation.routes.preference, RoutePreference::Shorter);
        let preference = shell.get_destinations().preference;
        assert_eq!(preference, RoutePreference::Shorter);
        assert!(!installation.updates.check, "{name}: the rest is read");
        // A default isn't written when something else is.
        shell.set_update_check(true).await.unwrap();
        assert_eq!(stored(&world, name).get("route_preference"), None, "{name}");
        shell.shutdown().await;
    }
}
