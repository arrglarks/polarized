//! Members of a map pass kills on to each other (spec #382 §4, ADR 0019).
//! Whole installations on an in-memory network instead of Tor, of which
//! only some read a fake zKillboard. Hostile peers are tested in
//! `polarized-runtime`.

use std::time::Duration;

use crate::common::kill_world::{KillWorld, MINUTE, create, files, join, shows};
use crate::common::{Recorder, eventually, invite, own_address};
use polarized_app::Shell;
use polarized_zkillboard::fake::FIRST_NUMBER;

/// `shell` waits until it is its turn to read, and reads until the file
/// after `newest` turned out not to be there yet.
async fn read_past(world: &KillWorld, shell: &Shell<Recorder>, newest: u64) {
    let [asked] = world.run(3 * MINUTE, [shell]).await;
    assert!(asked.contains(&Some(newest + 1)), "{asked:?}");
}

#[tokio::test]
async fn members_connected_through_another_and_late_ones_get_the_kills_too() {
    let world = KillWorld::new().await;
    // Only A reads. B knows A, and C is connected only to B: A is offline
    // when C joins, and the two can't reach each other.
    let a = world.reader("a", Duration::ZERO).await;
    let map = create(&a, "Chain").await;
    let b = world.other("b").await;
    join(&b, invite(&a, &map).await, &map, 1).await;

    world.publish(1);
    world.publish(2);
    let killed_at = world.killed_at();
    read_past(&world, &a, FIRST_NUMBER + 2).await;
    shows(&a, 2, killed_at).await;
    shows(&b, 2, killed_at).await;

    // A quits, and C joins late, from B alone.
    let addr_a = own_address(&a, &map).await;
    a.shutdown().await;
    let c = world.other("c").await;
    join(&c, invite(&b, &map).await, &map, 1).await;
    (world.network).keep_apart(&addr_a, &own_address(&c, &map).await);
    shows(&c, 2, killed_at).await;

    // A reader comes back and reads another. It reaches all.
    let a = world.reader("a", Duration::ZERO).await;
    // It has heard their number before time passes: hearing it only then
    // would start its wait again.
    shows(&a, 2, killed_at).await;
    world.publish(3);
    read_past(&world, &a, FIRST_NUMBER + 3).await;
    for shell in [&a, &b, &c] {
        shows(shell, 3, killed_at).await;
    }
    for shell in [a, b, c] {
        shell.shutdown().await;
    }
}

#[tokio::test]
async fn kills_heard_in_one_map_stay_out_of_the_installations_other_maps() {
    let world = KillWorld::new().await;
    let a = world.reader("a", Duration::ZERO).await;
    let shared = create(&a, "Shared").await;
    let b = world.other("b").await;
    let others = create(&b, "Others").await;
    let c = world.other("c").await;
    join(&c, invite(&b, &others).await, &others, 1).await;
    join(&b, invite(&a, &shared).await, &shared, 1).await;

    world.publish(1);
    let killed_at = world.killed_at();
    read_past(&world, &a, FIRST_NUMBER + 1).await;
    shows(&b, 1, killed_at).await;
    // The map B creates now is the active one.
    let later = create(&b, "Later").await;
    tokio::time::sleep(Duration::from_millis(500)).await;

    assert_eq!(b.get_kills().map_id, Some(later));
    assert_eq!(b.get_kills().systems, []);
    b.set_active_map(others.clone()).await.unwrap();
    assert_eq!(b.get_kills().systems, []);
    assert_eq!(c.get_kills().map_id, Some(others));
    assert_eq!(c.get_kills().systems, []);
    for shell in [a, b, c] {
        shell.shutdown().await;
    }
}

#[tokio::test]
async fn kills_heard_from_a_member_change_nothing_on_disk() {
    let world = KillWorld::new().await;
    let a = world.reader("a", Duration::ZERO).await;
    let map = create(&a, "Chain").await;
    let b = world.other("b").await;
    join(&b, invite(&a, &map).await, &map, 1).await;
    // B saves that A is online too, 5 seconds after it heard so (ADR 0022).
    // It is connected to A, so that has nothing to do with kills.
    let addr_a = own_address(&a, &map).await;
    let record = world.dir("b").join("maps").join(map.as_str());
    let record = record.join("map.json");
    eventually("B to save that A is online", || async {
        let saved = std::fs::read(&record).unwrap();
        let saved: serde_json::Value = serde_json::from_slice(&saved).unwrap();
        saved["known_seen"].get(addr_a.as_str()).map(|_| ())
    })
    .await;
    world.settle().await;
    let before = files(&world.dir("b"));

    world.publish(1);
    let killed_at = world.killed_at();
    read_past(&world, &a, FIRST_NUMBER + 1).await;
    shows(&b, 1, killed_at).await;
    tokio::time::sleep(Duration::from_millis(500)).await;

    assert_eq!(files(&world.dir("b")), before);
    a.shutdown().await;
    b.shutdown().await;
}
