//! When the routes are worked out again (S4), and that only what is new is
//! pushed (S6).

use super::*;
use polarized_app::topic::{ActiveMapView, RemovalChoice};

#[tokio::test]
async fn each_edit_to_the_map_or_its_homes_brings_new_counts() {
    let world = World::new().await;
    let shell = world.open("a").await;
    let map = map(&shell, "Chain", &[J123555]).await;
    shell.pin_system(map.clone(), JITA).await.unwrap();
    let selected = shell.select_system(map.clone(), Some(JITA)).await;
    selected.unwrap();
    let shows = async |expected: &[(&str, Option<u32>, Option<u32>)]| {
        pushed(&shell, &format!("{expected:?}"), |d| lines(d) == expected).await;
    };
    shows(&[("J123555", None, None)]).await;

    shell.connect(map.clone(), JITA, J123555).await.unwrap();
    shows(&[("J123555", Some(1), None)]).await;
    let hole = connection(JITA, J123555);
    (shell.report_mass(map.clone(), hole.clone(), MassState::Critical))
        .await
        .unwrap();
    shows(&[("J123555", None, Some(1))]).await;
    (shell.preview_connection_removal(map.clone(), hole, None))
        .await
        .unwrap();
    let removed = shell.confirm_removal(map.clone(), RemovalChoice::Remove);
    removed.await.unwrap();
    shows(&[("J123555", None, None)]).await;

    shell.add_home(map.clone(), PERIMETER).await.unwrap();
    shows(&[("Perimeter", Some(1), None), ("J123555", None, None)]).await;
    shell.remove_home(map, PERIMETER).await.unwrap();
    shows(&[("J123555", None, None)]).await;
    shell.shutdown().await;
}

// 43
#[tokio::test]
async fn an_edit_that_changes_no_line_pushes_nothing() {
    let world = World::new().await;
    let shell = world.open("a").await;
    let map = map(&shell, "Chain", &[PERIMETER]).await;
    shell.connect(map.clone(), PERIMETER, JITA).await.unwrap();
    let selected = shell.select_system(map.clone(), Some(JITA)).await;
    selected.unwrap();
    pushed(&shell, "the start", |d| d.start.is_some()).await;
    shell.sink().clear();

    let label = Some("Trade".to_owned());
    (shell.set_label(map.clone(), JITA, label.clone()))
        .await
        .unwrap();
    eventually("the label in the view", || async {
        let view = shell.sink().last::<ActiveMapView>()?.map?;
        view.systems.iter().any(|s| s.label == label).then_some(())
    })
    .await;

    // The next push is the next edit's, whose home is one jump away too.
    shell.add_home(map, MAURASI).await.unwrap();
    pushed(&shell, "the new home", |d| d.list.len() == 2).await;
    assert_eq!(shell.sink().all::<Destinations>().len(), 1);
    shell.shutdown().await;
}

#[tokio::test]
async fn the_first_change_is_pushed_at_once() {
    let world = World::new().await;
    let shell = world.open("a").await;
    let map = map(&shell, "Chain", &[PERIMETER]).await;
    shell.shutdown().await;
    drop(shell);
    // Longer than the test waits for a push.
    let shell = world.open_with_window("a", Duration::from_secs(600)).await;

    shell.select_system(map, Some(PERIMETER)).await.unwrap();

    pushed(&shell, "the start", |d| d.start.is_some()).await;
    shell.shutdown().await;
}

// As for `active_map_view`: many small edits don't bring a search each.
#[tokio::test]
async fn changes_after_a_search_that_found_nothing_new_are_combined_too() {
    let world = World::new().await;
    let shell = world.open("a").await;
    let map = map(&shell, "Chain", &[PERIMETER, JITA]).await;
    let shell = idle_for_a_window(&world, shell, map).await;

    let searched_at = Instant::now();
    shell.pick_destination(None).unwrap();
    // Time for the search.
    tokio::time::sleep(MOMENT).await;
    shell.pick_destination(Some(PERIMETER)).unwrap();

    pushed(&shell, "the pick", |d| d.picked.is_some()).await;
    assert!(searched_at.elapsed() >= WINDOW);
    shell.shutdown().await;
}

#[tokio::test]
async fn changes_after_a_push_are_combined_until_the_window_is_over() {
    const WINDOW: Duration = Duration::from_millis(300);
    let world = World::new().await;
    let shell = world.open_with_window("a", WINDOW).await;
    let homes = [PERIMETER, MAURASI, JITA];
    let map = map(&shell, "Chain", &homes).await;
    for home in homes.into_iter().cycle().take(10) {
        shell.select_system(map.clone(), Some(home)).await.unwrap();
    }
    shell.add_home(map, AMARR).await.unwrap();

    pushed(&shell, "the last change", |d| d.list.len() == 4).await;

    let pushes = shell.sink().timed::<Destinations>();
    for pair in pushes.windows(2) {
        let [(first, _), (second, _)] = pair else {
            unreachable!()
        };
        assert!(*second - *first >= WINDOW, "{pushes:#?}");
    }
    shell.shutdown().await;
}
