//! Where routes start (S1, #790): at the selected system, which follows the
//! character that jumped last, or with none at that character's system.

use super::*;
use polarized_app::topic::CharacterId;

const ALT: u64 = 2_112_625_429;

/// Waits until routes start in `system`, with the followed character's name
/// if `character` is given, and gives the push that says so.
async fn starts(shell: &Shell<Recorder>, system: u32, character: Option<&str>) -> Destinations {
    let what = format!("a start in {system}, {character:?}");
    pushed(shell, &what, |d| {
        d.start
            .as_ref()
            .is_some_and(|s| s.system_id == system && s.character.as_deref() == character)
    })
    .await
}

/// What `shell`'s view says is selected.
async fn selected(shell: &Shell<Recorder>) -> Option<u32> {
    let view = shell.get_active_map_view().await.unwrap().map.unwrap();
    view.selected
}

/// Waits until routes start nowhere, and checks that `homes` are still
/// listed, without counts.
async fn starts_nowhere(shell: &Shell<Recorder>, homes: &[&str]) {
    let shown = pushed(shell, "no start", |d| d.start.is_none()).await;
    let expected: Vec<_> = homes.iter().map(|home| (*home, None, None)).collect();
    assert_eq!(lines(&shown), expected);
}

// 40
#[tokio::test]
async fn the_start_follows_the_character_and_names_it_only_off_the_map() {
    let world = World::new().await;
    let shell = world.open("a").await;
    let map = map(&shell, "Chain", &[PERIMETER, J123555]).await;
    shell.connect(map.clone(), J123555, JITA).await.unwrap();
    world.log_in(&shell, ARR, "Arr Glarks", J123555).await;
    starts(&shell, J123555, None).await;

    // Picked by hand, until the next jump.
    let picked = shell.select_system(map.clone(), Some(PERIMETER)).await;
    picked.unwrap();
    starts(&shell, PERIMETER, None).await;
    world.jump(&shell, ARR, JITA).await;
    let from_jita = starts(&shell, JITA, None).await;
    let expected = [("J123555", Some(1), None), ("Perimeter", Some(1), None)];
    assert_eq!(lines(&from_jita), expected);

    // By gate, to a system that isn't on the map.
    world.jump(&shell, ARR, MAURASI).await;
    let from_maurasi = starts(&shell, MAURASI, Some("Arr Glarks")).await;
    let expected = [("Perimeter", Some(1), None), ("J123555", Some(2), None)];
    assert_eq!(lines(&from_maurasi), expected);
    // What the view says is selected stays as it was: nothing off the map.
    assert_eq!(selected(&shell).await, None);

    world.jump(&shell, ARR, JITA).await;
    starts(&shell, JITA, None).await;
    shell.shutdown().await;
}

// 41
#[tokio::test]
async fn with_nothing_selected_and_nobody_online_the_homes_stay_without_counts() {
    let world = World::new().await;
    let shell = world.open("a").await;
    let map = map(&shell, "Chain", &[PERIMETER, J123555]).await;
    let homes = ["J123555", "Perimeter"];
    starts_nowhere(&shell, &homes).await;

    let picked = shell.select_system(map.clone(), Some(PERIMETER)).await;
    picked.unwrap();
    starts(&shell, PERIMETER, None).await;
    shell.select_system(map.clone(), None).await.unwrap();
    starts_nowhere(&shell, &homes).await;

    world.log_in(&shell, ARR, "Arr Glarks", MAURASI).await;
    starts(&shell, MAURASI, Some("Arr Glarks")).await;
    world.sso.update_character(ARR, |c| c.online = false);
    // ESI's online state is asked for less often than the location.
    world.poll(&shell, 120).await;
    starts_nowhere(&shell, &homes).await;
    shell.shutdown().await;
}

#[tokio::test]
async fn with_the_selection_cleared_routes_start_at_the_followed_character_and_name_it() {
    let world = World::new().await;
    let shell = world.open("a").await;
    let map = map(&shell, "Chain", &[PERIMETER, JITA]).await;
    world.log_in(&shell, ARR, "Arr Glarks", JITA).await;
    starts(&shell, JITA, None).await;

    // On the map, where nothing is marked as selected any more.
    shell.select_system(map.clone(), None).await.unwrap();
    let from_jita = starts(&shell, JITA, Some("Arr Glarks")).await;
    let expected = [("Jita", Some(0), None), ("Perimeter", Some(1), None)];
    assert_eq!(lines(&from_jita), expected);
    assert_eq!(selected(&shell).await, None);

    // Off the map.
    world.jump(&shell, ARR, MAURASI).await;
    starts(&shell, MAURASI, Some("Arr Glarks")).await;
    let picked = shell.select_system(map.clone(), Some(PERIMETER)).await;
    picked.unwrap();
    starts(&shell, PERIMETER, None).await;
    shell.select_system(map, None).await.unwrap();
    let from_maurasi = starts(&shell, MAURASI, Some("Arr Glarks")).await;
    let expected = [("Jita", Some(1), None), ("Perimeter", Some(1), None)];
    assert_eq!(lines(&from_maurasi), expected);
    assert_eq!(selected(&shell).await, None);
    shell.shutdown().await;
}

#[tokio::test]
async fn with_the_selection_cleared_the_start_goes_to_the_next_character_online() {
    let world = World::new().await;
    let shell = world.open("a").await;
    let map = map(&shell, "Chain", &[PERIMETER]).await;
    world.log_in(&shell, ARR, "Arr Glarks", JITA).await;
    world.log_in(&shell, ALT, "Alt Glarks", JITA).await;
    world.jump(&shell, ALT, NEW_CALDARI).await;
    world.jump(&shell, ARR, MAURASI).await;
    shell.select_system(map, None).await.unwrap();
    starts(&shell, MAURASI, Some("Arr Glarks")).await;

    world.sso.update_character(ARR, |c| c.online = false);
    // ESI's online state is asked for less often than the location.
    world.poll(&shell, 120).await;
    starts(&shell, NEW_CALDARI, Some("Alt Glarks")).await;

    shell.logout_character(CharacterId(ALT)).await.unwrap();
    starts_nowhere(&shell, &["Perimeter"]).await;
    shell.shutdown().await;
}

#[tokio::test]
async fn a_picked_system_that_leaves_the_map_hands_the_start_to_the_followed_character() {
    let world = World::new().await;
    let (a, b) = (world.open("a").await, world.open("b").await);
    let map = map(&a, "Chain", &[PERIMETER]).await;
    b.join_map(invite(&a, &map).await).await.unwrap();
    world.log_in(&a, ARR, "Arr Glarks", MAURASI).await;
    for remover in [&a, &b] {
        a.pin_system(map.clone(), JITA).await.unwrap();
        eventually("the pin in B", || async {
            let view = b.get_active_map_view().await.ok()?.map?;
            view.systems.iter().any(|s| s.id == JITA).then_some(())
        })
        .await;
        a.select_system(map.clone(), Some(JITA)).await.unwrap();
        starts(&a, JITA, None).await;

        remover.unpin_system(map.clone(), JITA).await.unwrap();

        starts(&a, MAURASI, Some("Arr Glarks")).await;
        assert_eq!(selected(&a).await, None);
        eventually("no pin in B", || async {
            let view = b.get_active_map_view().await.ok()?.map?;
            view.systems.iter().all(|s| s.id != JITA).then_some(())
        })
        .await;
    }
    a.shutdown().await;
    b.shutdown().await;
}

// 41
#[tokio::test]
async fn a_picked_system_that_another_member_takes_off_the_map_is_no_start() {
    let world = World::new().await;
    let (a, b) = (world.open("a").await, world.open("b").await);
    let map = map(&a, "Chain", &[PERIMETER]).await;
    a.pin_system(map.clone(), JITA).await.unwrap();
    b.join_map(invite(&a, &map).await).await.unwrap();
    eventually("the pin in B", || async {
        let view = b.get_active_map_view().await.ok()?.map?;
        view.systems.iter().any(|s| s.id == JITA).then_some(())
    })
    .await;
    a.select_system(map.clone(), Some(JITA)).await.unwrap();
    starts(&a, JITA, None).await;

    b.unpin_system(map, JITA).await.unwrap();

    starts_nowhere(&a, &["Perimeter"]).await;
    a.shutdown().await;
    b.shutdown().await;
}

#[tokio::test]
async fn another_active_map_has_its_own_homes_and_start() {
    let world = World::new().await;
    let shell = world.open("a").await;
    let first = map(&shell, "First", &[PERIMETER]).await;
    let picked = shell.select_system(first.clone(), Some(PERIMETER)).await;
    picked.unwrap();
    starts(&shell, PERIMETER, None).await;
    let second = map(&shell, "Second", &[MAURASI]).await;
    starts_nowhere(&shell, &["Maurasi"]).await;

    shell.set_active_map(first.clone()).await.unwrap();
    let shown = pushed(&shell, "the first map", |d| {
        d.map_id.as_ref() == Some(&first)
    })
    .await;
    assert_eq!(lines(&shown), [("Perimeter", Some(0), None)]);

    shell.leave_map(first).await.unwrap();
    let shown = pushed(&shell, "the second map", |d| {
        d.map_id.as_ref() == Some(&second)
    })
    .await;
    assert_eq!(lines(&shown), [("Maurasi", None, None)]);
    shell.leave_map(second).await.unwrap();
    let shown = pushed(&shell, "no map", |d| d.map_id.is_none()).await;
    assert_eq!((shown.start, shown.list), (None, Vec::new()));
    shell.shutdown().await;
}

#[tokio::test]
async fn logging_the_followed_character_out_ends_its_start() {
    let world = World::new().await;
    let shell = world.open("a").await;
    map(&shell, "Chain", &[PERIMETER]).await;
    world.log_in(&shell, ARR, "Arr Glarks", JITA).await;
    starts(&shell, JITA, Some("Arr Glarks")).await;

    shell.logout_character(CharacterId(ARR)).await.unwrap();

    starts_nowhere(&shell, &["Perimeter"]).await;
    shell.shutdown().await;
}

#[tokio::test]
async fn a_picked_system_is_a_start_while_another_members_character_gives_it_a_card() {
    let world = World::new().await;
    let (a, b) = (world.open("a").await, world.open("b").await);
    let map = map(&a, "Chain", &[PERIMETER]).await;
    b.join_map(invite(&a, &map).await).await.unwrap();
    world.log_in(&b, ARR, "Arr Glarks", J105443).await;
    eventually("the card in A", || async {
        let view = a.get_active_map_view().await.ok()?.map?;
        view.systems.iter().any(|s| s.id == J105443).then_some(())
    })
    .await;
    a.select_system(map, Some(J105443)).await.unwrap();
    starts(&a, J105443, None).await;

    world.sso.update_character(ARR, |c| c.online = false);
    world.poll(&b, 120).await;

    starts_nowhere(&a, &["Perimeter"]).await;
    a.shutdown().await;
    b.shutdown().await;
}
