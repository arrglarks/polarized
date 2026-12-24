//! Members of a map pass kills on to each other (spec #382 §4, ADR 0019).
//! Whole installations on an in-memory network instead of Tor, of which
//! only some read a fake zKillboard. Hostile peers are tested in
//! `polarized-runtime`.

mod common;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use common::kill_world::{KillWorld, MINUTE, create, join, shows};
use common::{Recorder, eventually, invite};
use polarized_app::Shell;
use polarized_zkillboard::fake::FIRST_NUMBER;

/// `shell` waits until it is its turn to read, and reads until the file
/// after `newest` turned out not to be there yet.
async fn read_past(world: &KillWorld, shell: &Shell<Recorder>, newest: u64) {
    let [asked] = world.run(3 * MINUTE, [shell]).await;
    assert!(asked.contains(&Some(newest + 1)), "{asked:?}");
}

/// Every file under `dir`, with what it holds.
fn files(dir: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut found = BTreeMap::new();
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            found.append(&mut files(&path));
        } else {
            found.insert(path.clone(), std::fs::read(path).unwrap());
        }
    }
    found
}

#[tokio::test]
async fn members_connected_through_another_and_late_ones_get_the_kills_too() {
    let world = KillWorld::new().await;
    // Only A reads. B knows A, and C knows only B, as A is offline when C
    // joins and B's invite is the one it has.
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
    a.shutdown().await;
    let c = world.other("c").await;
    join(&c, invite(&b, &map).await, &map, 1).await;
    shows(&c, 2, killed_at).await;

    // A reader comes back and reads another. It reaches all.
    let a = world.reader("a", Duration::ZERO).await;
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
    eventually("B to hold the map", || async {
        let view = b.get_active_map_view().await.ok()?.map?;
        (view.systems.len() == 1).then_some(())
    })
    .await;
    tokio::time::sleep(Duration::from_millis(500)).await;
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
