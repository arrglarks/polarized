//! The picked destination and its routes in full (T2), and how long a pick
//! lasts (T5).

use super::*;
use polarized_app::topic::{
    ActiveMapView, EolStage, FullRoute, PickedDestination, RouteConnection, RouteEntry, RouteNote,
    RouteSpace, RouteSystem, ScanGroup, SignatureGroup, Size,
};

/// The picked destination and, for its main and its doubtful route, the
/// names of the systems on it.
type Picked<'a> = (u32, Option<Vec<&'a str>>, Option<Vec<&'a str>>);

fn picked(destinations: &Destinations) -> Option<Picked<'_>> {
    fn names(route: &Option<FullRoute>) -> Option<Vec<&str>> {
        let systems = &route.as_ref()?.systems;
        Some(systems.iter().map(|s| s.system_name.as_str()).collect())
    }
    let picked = destinations.picked.as_ref()?;
    Some((
        picked.system_id,
        names(&picked.main),
        names(&picked.doubtful),
    ))
}

/// Waits until this is picked, or nothing.
async fn picks(shell: &Shell<Recorder>, expected: Option<Picked<'_>>) {
    pushed(shell, &format!("{expected:?}"), |d| picked(d) == expected).await;
}

// T2
#[tokio::test]
async fn the_picked_destination_has_both_its_routes_in_full() {
    let world = World::new().await;
    let shell = world.open("a").await;
    let map = map(&shell, "Chain", &[PERIMETER, TAMA]).await;
    // To Perimeter by gate, or through the C1.
    shell.connect(map.clone(), JITA, J105443).await.unwrap();
    (shell.connect(map.clone(), J105443, PERIMETER))
        .await
        .unwrap();
    let hole = connection(J105443, PERIMETER);
    for (system, sig) in [(J105443, "ABC-123"), (PERIMETER, "XYZ-789")] {
        let group = SignatureGroup::Wormhole;
        (shell.add_signature(
            map.clone(),
            system,
            sig.into(),
            ScanGroup::Signature,
            group,
            None,
        ))
        .await
        .unwrap();
        (shell.claim_signature(map.clone(), hole.clone(), system, Some(sig.into())))
            .await
            .unwrap();
    }
    (shell.set_connection_size(map.clone(), hole.clone(), Some(Size::M)))
        .await
        .unwrap();
    (shell.report_eol(map.clone(), hole.clone(), EolStage::Eol1h))
        .await
        .unwrap();
    (shell.report_mass(map.clone(), hole.clone(), MassState::Critical))
        .await
        .unwrap();
    (shell.select_system(map.clone(), Some(J105443)))
        .await
        .unwrap();
    let before = pushed(&shell, "both counts", |d| {
        lines(d).contains(&("Perimeter", Some(2), Some(1)))
    })
    .await;
    assert_eq!(before.picked, None);

    shell.pick_destination(Some(PERIMETER)).unwrap();

    let system = |system_id, name: &str, region: &str, security: &str| RouteSystem {
        system_id,
        system_name: name.into(),
        region: Some(region.into()),
        security: Some(security.into()),
        class: Some("HS".into()),
        space: RouteSpace::HighSec,
        entered: Some(RouteEntry::Gate),
    };
    let start = RouteSystem {
        class: Some("C1".into()),
        space: RouteSpace::JSpace,
        entered: None,
        ..system(J105443, "J105443", "A-R00001", "-1.0")
    };
    let shown = pushed(&shell, "the pick", |d| d.picked.is_some()).await;
    let view = shell.sink().last::<ActiveMapView>().unwrap().map.unwrap();
    let line = |id: &str| view.connections.iter().find(|c| c.id == id).unwrap();
    assert!(line(&hole).estimate.is_some());
    let to_jita = connection(JITA, J105443);
    let jita = RouteSystem {
        entered: Some(RouteEntry::Connection(RouteConnection {
            size: line(&to_jita).size,
            id: to_jita,
            sig_id: None,
            mass: None,
            doubtful: false,
            estimate: None,
        })),
        ..system(JITA, "Jita", "The Forge", "0.9")
    };
    let perimeter = system(PERIMETER, "Perimeter", "The Forge", "0.9");
    let expected = PickedDestination {
        system_id: PERIMETER,
        main: Some(FullRoute {
            systems: vec![start.clone(), jita, perimeter.clone()],
            notes: vec![],
        }),
        doubtful: Some(FullRoute {
            systems: vec![
                start,
                RouteSystem {
                    // The signature in the C1, where it is entered from.
                    entered: Some(RouteEntry::Connection(RouteConnection {
                        estimate: line(&hole).estimate,
                        id: hole,
                        sig_id: Some("ABC-123".into()),
                        size: Some(Size::M),
                        mass: Some(MassState::Critical),
                        doubtful: true,
                    })),
                    ..perimeter
                },
            ],
            notes: vec![],
        }),
    };
    assert_eq!(shown.picked, Some(expected));
    assert_eq!(shell.get_destinations(), shown);
    // The other way round, the signature is the one in Perimeter.
    shell.add_home(map.clone(), J105443).await.unwrap();
    pushed(&shell, "the C1", |d| d.list.len() == 3).await;
    shell.pick_destination(Some(J105443)).unwrap();
    shell.select_system(map, Some(PERIMETER)).await.unwrap();
    pushed(&shell, "the way back", |d| {
        let back = || d.picked.as_ref()?.doubtful.as_ref()?.systems.last();
        let entered = back().and_then(|system| system.entered.clone());
        matches!(entered, Some(RouteEntry::Connection(c)) if c.sig_id.as_deref() == Some("XYZ-789"))
    })
    .await;
    shell.shutdown().await;
}

// T2: which routes have which notes is tested in `core`.
#[tokio::test]
async fn a_route_in_full_has_what_to_know_before_flying_it() {
    const ZARZAKH: u32 = 30_100_000;
    /// Next to Zarzakh.
    const ALSAVOINON: u32 = 30_003_841;
    /// In Pochven, next to each other.
    const NALVULA: u32 = 30_001_445;
    const KINO: u32 = 30_001_372;
    let notes = |d: &Destinations| Some(d.picked.as_ref()?.main.as_ref()?.notes.clone());

    let world = World::new().await;
    let shell = world.open("a").await;
    let map = map(&shell, "Chain", &[ZARZAKH, KINO]).await;
    (shell.connect(map.clone(), ALSAVOINON, NALVULA))
        .await
        .unwrap();
    (shell.select_system(map.clone(), Some(ZARZAKH)))
        .await
        .unwrap();
    pushed(&shell, "the start", |d| d.start.is_some()).await;
    shell.pick_destination(Some(KINO)).unwrap();
    let by_gate = vec!["Zarzakh", "Alsavoinon", "Nalvula", "Kino"];
    picks(&shell, Some((KINO, Some(by_gate), None))).await;
    let standing = RouteNote::Standing {
        system_name: "Kino".into(),
    };
    assert_eq!(
        notes(&shell.get_destinations()),
        Some(vec![RouteNote::GateLock, standing])
    );

    // Neither matters through a connection.
    shell.connect(map, ZARZAKH, KINO).await.unwrap();
    picks(&shell, Some((KINO, Some(vec!["Zarzakh", "Kino"]), None))).await;
    assert_eq!(notes(&shell.get_destinations()), Some(vec![]));
    shell.shutdown().await;
}

// 46
#[tokio::test]
async fn the_picked_route_shrinks_as_it_is_flown_until_the_character_is_there() {
    let world = World::new().await;
    let shell = world.open("a").await;
    let map = map(&shell, "Chain", &[PERIMETER, J123555]).await;
    for (a, b) in [(J123555, J105443), (J105443, JITA)] {
        shell.connect(map.clone(), a, b).await.unwrap();
    }
    world.log_in(&shell, ARR, "Arr Glarks", J123555).await;
    pushed(&shell, "the start", |d| d.start.is_some()).await;
    shell.pick_destination(Some(PERIMETER)).unwrap();
    let whole = ["J123555", "J105443", "Jita", "Perimeter"];
    picks(&shell, Some((PERIMETER, Some(whole.to_vec()), None))).await;

    for (jumped, system) in [(1, J105443), (2, JITA), (3, PERIMETER)] {
        world.jump(&shell, ARR, system).await;
        picks(
            &shell,
            Some((PERIMETER, Some(whole[jumped..].to_vec()), None)),
        )
        .await;
    }
    let there = shell.get_destinations();
    assert!(there.list[0].is_start && there.list[0].system_id == PERIMETER);
    shell.shutdown().await;
}

#[tokio::test]
async fn a_pick_stays_without_a_route_and_without_a_start() {
    let world = World::new().await;
    let shell = world.open("a").await;
    let map = map(&shell, "Chain", &[J123555, JITA]).await;
    shell.connect(map.clone(), J123555, JITA).await.unwrap();
    let selected = shell.select_system(map.clone(), Some(JITA)).await;
    selected.unwrap();
    pushed(&shell, "the start", |d| d.start.is_some()).await;
    shell.pick_destination(Some(J123555)).unwrap();
    let route = vec!["Jita", "J123555"];
    picks(&shell, Some((J123555, Some(route), None))).await;

    let hole = connection(JITA, J123555);
    (shell.mark_collapsed(map.clone(), hole)).await.unwrap();
    picks(&shell, Some((J123555, None, None))).await;
    shell.select_system(map.clone(), None).await.unwrap();
    pushed(&shell, "no start", |d| d.start.is_none()).await;
    picks(&shell, Some((J123555, None, None))).await;

    for to in [J123555, JITA] {
        shell.connect(map.clone(), J105443, to).await.unwrap();
    }
    shell.select_system(map, Some(JITA)).await.unwrap();
    let route = vec!["Jita", "J105443", "J123555"];
    picks(&shell, Some((J123555, Some(route), None))).await;
    shell.shutdown().await;
}

#[tokio::test]
async fn one_destination_at_a_time_is_picked_until_it_is_closed() {
    let world = World::new().await;
    let shell = world.open("a").await;
    map(&shell, "Chain", &[PERIMETER, JITA]).await;

    for home in [PERIMETER, JITA] {
        shell.pick_destination(Some(home)).unwrap();
        picks(&shell, Some((home, None, None))).await;
    }
    let refused = shell.pick_destination(Some(AMARR)).unwrap_err();
    assert_eq!(refused.message, "Amarr isn't a destination");
    assert_eq!(
        picked(&shell.get_destinations()),
        Some((JITA, None, None)),
        "a refused pick changes nothing"
    );
    shell.pick_destination(None).unwrap();
    picks(&shell, None).await;
    shell.shutdown().await;
}

// 47
#[tokio::test]
async fn a_pick_ends_with_its_destination_and_with_another_active_map() {
    let world = World::new().await;
    let shell = world.open("a").await;
    let first = map(&shell, "First", &[PERIMETER, JITA]).await;
    shell.pick_destination(Some(PERIMETER)).unwrap();
    picks(&shell, Some((PERIMETER, None, None))).await;

    shell.remove_home(first.clone(), PERIMETER).await.unwrap();
    let left = pushed(&shell, "one home", |d| d.list.len() == 1).await;
    assert_eq!(left.picked, None);
    shell.add_home(first.clone(), PERIMETER).await.unwrap();
    let back = pushed(&shell, "both homes", |d| d.list.len() == 2).await;
    assert_eq!(back.picked, None, "it isn't picked again by itself");

    shell.pick_destination(Some(PERIMETER)).unwrap();
    picks(&shell, Some((PERIMETER, None, None))).await;
    let second = map(&shell, "Second", &[PERIMETER]).await;
    assert_eq!(shell.get_destinations().picked, None);
    shell.set_active_map(first.clone()).await.unwrap();
    let again = pushed(&shell, "the first map", |d| {
        d.map_id.as_ref() == Some(&first)
    })
    .await;
    assert_eq!(again.picked, None);

    shell.pick_destination(Some(PERIMETER)).unwrap();
    picks(&shell, Some((PERIMETER, None, None))).await;
    shell.leave_map(first).await.unwrap();
    let other = pushed(&shell, "the second map", |d| {
        d.map_id.as_ref() == Some(&second)
    })
    .await;
    assert_eq!(other.picked, None);
    shell.shutdown().await;
}
