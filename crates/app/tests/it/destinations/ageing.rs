//! That routes change with time alone (S5). When a connection's standing
//! changes is tested in `core`.

use super::*;
use polarized_app::topic::UtcMillis;

const MINUTE: Duration = Duration::from_secs(60);
const HOUR: Duration = Duration::from_secs(3600);

fn millis(at: SystemTime) -> UtcMillis {
    let since_epoch = at.duration_since(SystemTime::UNIX_EPOCH).unwrap();
    UtcMillis(since_epoch.as_millis() as i64)
}

/// `shell` creates a map whose home, J123555, is one jump from the start,
/// Jita, through a connection first seen at `seen`. Of `hole_type` if that is
/// given, on J123555's side. The topic shows the route once this returns.
async fn map_with_hole(
    shell: &Shell<Recorder>,
    seen: SystemTime,
    hole_type: Option<&str>,
) -> UiMapId {
    let map = map(shell, "Chain", &[J123555]).await;
    let hole = connection(JITA, J123555);
    shell.connect(map.clone(), JITA, J123555).await.unwrap();
    if let Some(hole_type) = hole_type {
        let hole_type = Some(hole_type.into());
        (shell.set_hole_type(map.clone(), hole.clone(), J123555, hole_type))
            .await
            .unwrap();
    }
    (shell.set_first_seen(map.clone(), hole, millis(seen)))
        .await
        .unwrap();
    let selected = shell.select_system(map.clone(), Some(JITA)).await;
    selected.unwrap();
    pushed(shell, "the route", |d| lines(d) == [MAIN]).await;
    map
}

/// The home's line with a main route, with only a doubtful one, and with
/// none.
const MAIN: (&str, Option<u32>, Option<u32>) = ("J123555", Some(1), None);
const DOUBTFUL: (&str, Option<u32>, Option<u32>) = ("J123555", None, Some(1));
const NO_ROUTE: (&str, Option<u32>, Option<u32>) = ("J123555", None, None);

/// Checks every quarter of an hour from `from` until a minute before `to`,
/// then at `to`: only the last check pushes, once, and the home's line is
/// `then`.
async fn pass(
    shell: &Shell<Recorder>,
    from: SystemTime,
    to: SystemTime,
    then: (&str, Option<u32>, Option<u32>),
) {
    shell.sink().clear();
    let mut at = from;
    while at < to - MINUTE {
        shell.age_routes_at(at);
        // Time for a push that shouldn't come.
        tokio::time::sleep(Duration::from_millis(5)).await;
        at += 15 * MINUTE;
    }
    shell.age_routes_at(to - MINUTE);
    tokio::time::sleep(Duration::from_millis(20)).await;
    assert_eq!(shell.sink().all::<Destinations>(), [], "before {then:?}");

    shell.age_routes_at(to);
    pushed(shell, &format!("{then:?}"), |d| lines(d) == [then]).await;
    assert_eq!(shell.sink().all::<Destinations>().len(), 1);
}

// 42
#[tokio::test]
async fn a_connection_that_reaches_end_of_life_and_expires_pushes_new_routes_each_time() {
    let world = World::new().await;
    let shell = world.open("a").await;
    let seen = SystemTime::now();
    // B274 lives for 24 hours.
    map_with_hole(&shell, seen, Some("B274")).await;

    // EOL 4h, at 20 hours, is still counted on by default.
    let eol_1h = seen + 23 * HOUR;
    pass(&shell, seen, eol_1h, DOUBTFUL).await;
    let expired = seen + 24 * HOUR;
    pass(&shell, eol_1h, expired, NO_ROUTE).await;
    shell.shutdown().await;
}

// 42
#[tokio::test]
async fn a_connection_of_unknown_type_pushes_new_routes_once_48_hours_old() {
    let world = World::new().await;
    let shell = world.open("a").await;
    let seen = SystemTime::now();
    map_with_hole(&shell, seen, None).await;

    let gone = seen + 48 * HOUR;
    pass(&shell, seen, gone, NO_ROUTE).await;
    shell.shutdown().await;
}

#[tokio::test]
async fn an_edit_after_a_check_goes_by_the_time_of_the_check() {
    let world = World::new().await;
    let shell = world.open("a").await;
    let seen = SystemTime::now();
    let map = map_with_hole(&shell, seen, None).await;
    // Days at once, as after a computer slept.
    shell.age_routes_at(seen + 100 * HOUR);
    pushed(&shell, "no route", |d| lines(d) == [NO_ROUTE]).await;
    shell.sink().clear();

    shell.add_home(map, PERIMETER).await.unwrap();

    let topic = pushed(&shell, "the new home", |d| d.list.len() == 2).await;
    assert_eq!(lines(&topic), [("Perimeter", Some(1), None), NO_ROUTE]);
    assert_eq!(shell.get_destinations(), topic);
    shell.shutdown().await;
}

#[tokio::test]
async fn once_started_the_check_goes_by_the_time_now() {
    let world = World::new().await;
    let shell = world.open("a").await;
    let now = SystemTime::now();
    shell.age_routes_at(now - 2 * HOUR);
    map_with_hole(&shell, now - 49 * HOUR, None).await;

    shell.start_ageing_routes();

    pushed(&shell, "no route", |d| lines(d) == [NO_ROUTE]).await;
    shell.shutdown().await;
}
