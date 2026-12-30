//! Kills from zKillboard switched off and on again (spec #382 §9): the
//! installation then neither asks for kills nor shows any, but still passes
//! on what it hears.

use std::time::Duration;

use crate::common::kill_world::{
    J150625, KillWorld, MINUTE, SECOND, connected, create, feed, join, shows,
};
use crate::common::{invite, own_address};
use polarized_app::topic::{Installation, KillFeedState, Kills, KillsChoice};
use polarized_zkillboard::fake::FakeAnswer;

const NOBODY_ASKED: [Option<u64>; 0] = [];

#[tokio::test]
async fn switched_off_it_asks_for_nothing_and_shows_nothing_also_after_a_restart() {
    let world = KillWorld::new().await;
    let a = world.reader("a", Duration::ZERO).await;
    assert_eq!(a.get_installation().kills.choice, KillsChoice::ShowAndWarn);
    create(&a, "Chain").await;
    world.publish(1);
    world.run(20 * SECOND, [&a]).await;
    shows(&a, 1, world.killed_at()).await;

    a.set_kills(KillsChoice::Off).await.unwrap();

    let pushed = a.sink().last::<Installation>().unwrap();
    assert_eq!(pushed.kills.choice, KillsChoice::Off);
    assert_eq!(feed(&a).await, KillFeedState::Off);
    assert_eq!(a.sink().last::<Kills>().unwrap().systems, []);
    world.publish(2);
    assert_eq!(world.run(5 * MINUTE, [&a]).await, [NOBODY_ASKED]);
    a.shutdown().await;
    drop(a);

    let a = world.reader("a", Duration::ZERO).await;
    assert_eq!(a.get_installation().kills.choice, KillsChoice::Off);
    assert_eq!(world.run(5 * MINUTE, [&a]).await, [NOBODY_ASKED]);
    assert_eq!(a.get_kills().feed.state, KillFeedState::Off);
    assert_eq!(a.get_kills().systems, []);

    // Alone on the map, it reads again at once, and what it missed too.
    a.set_kills(KillsChoice::Show).await.unwrap();
    world.run(20 * SECOND, [&a]).await;
    shows(&a, 2, world.killed_at()).await;
    a.shutdown().await;
}

#[tokio::test]
async fn off_is_no_danger_whatever_went_wrong_before_and_needs_a_map() {
    let world = KillWorld::new().await;
    let a = world.reader("a", Duration::ZERO).await;
    a.set_kills(KillsChoice::Off).await.unwrap();
    assert_eq!(a.get_kills().feed.state, KillFeedState::NoMap);
    a.set_kills(KillsChoice::Show).await.unwrap();
    create(&a, "Chain").await;
    world.zkillboard.answer(FakeAnswer::Status(503));
    world.run(5 * SECOND, [&a]).await;
    assert!(a.get_kills().feed.danger);

    a.set_kills(KillsChoice::Off).await.unwrap();

    assert_eq!(feed(&a).await, KillFeedState::Off);
    assert!(!a.get_kills().feed.danger);
    a.shutdown().await;
}

#[tokio::test]
async fn switched_off_it_still_passes_kills_and_numbers_on() {
    let world = KillWorld::new().await;
    // A and C are connected only through B: A is offline when C joins, and
    // the two can't reach each other.
    let a = world.reader("a", Duration::ZERO).await;
    let map = create(&a, "Chain").await;
    let b = world.reader("b", Duration::ZERO).await;
    b.set_kills(KillsChoice::Off).await.unwrap();
    join(&b, invite(&a, &map).await, &map, 1).await;
    let addr_a = own_address(&a, &map).await;
    a.shutdown().await;
    drop(a);
    let c = world.reader("c", Duration::ZERO).await;
    join(&c, invite(&b, &map).await, &map, 1).await;
    (world.network).keep_apart(&addr_a, &own_address(&c, &map).await);
    let a = world.reader("a", Duration::ZERO).await;
    connected(&a, 1).await;

    // A gets to read first. C never does: only the numbers B passes on say
    // that somebody reads.
    world.run(3 * MINUTE, [&a, &b]).await;
    for id in 1..=5 {
        world.publish(id);
        let [_, by_b, by_c] = world.run(MINUTE, [&a, &b, &c]).await;
        assert_eq!(by_b, NOBODY_ASKED);
        assert_eq!(by_c, NOBODY_ASKED);
        shows(&a, id as u32, world.killed_at()).await;
        shows(&c, id as u32, world.killed_at()).await;
    }
    assert_eq!(b.get_kills().systems, []);

    // B shows what it heard as soon as it is asked to.
    b.set_kills(KillsChoice::Show).await.unwrap();
    shows(&b, 5, world.killed_at()).await;
    let latest_at = Some(world.killed_at());
    let from_a = KillFeedState::FromAnotherMember { latest_at };
    assert_eq!(feed(&b).await, from_a);
    for shell in [a, b, c] {
        shell.shutdown().await;
    }
}

#[tokio::test]
async fn when_the_reader_switches_kills_off_another_member_takes_over() {
    let world = KillWorld::new().await;
    let a = world.reader("a", Duration::ZERO).await;
    let map = create(&a, "Chain").await;
    let first = world.publish(1);
    world.run(20 * SECOND, [&a]).await;
    let b = world.reader("b", Duration::ZERO).await;
    join(&b, invite(&a, &map).await, &map, 1).await;
    shows(&b, 1, world.killed_at()).await;

    a.set_kills(KillsChoice::Off).await.unwrap();
    let missed = world.publish(2);
    let [by_a, by_b] = world.run(3 * MINUTE, [&a, &b]).await;

    assert_eq!(by_a, NOBODY_ASKED);
    assert!(by_b.contains(&Some(missed)), "{by_b:?}");
    assert!(!by_b.contains(&None), "it went on from {first}: {by_b:?}");
    shows(&b, 2, world.killed_at()).await;

    // A has them from B once it is on again, and B goes on reading.
    a.set_kills(KillsChoice::Show).await.unwrap();
    shows(&a, 2, world.killed_at()).await;
    world.publish(3);
    let [by_a, _] = world.run(MINUTE, [&a, &b]).await;
    assert_eq!(by_a, NOBODY_ASKED);
    shows(&a, 3, world.killed_at()).await;
    let system = &a.get_kills().systems[0];
    assert_eq!((system.system_id, system.count), (J150625, 3));
    for shell in [a, b] {
        shell.shutdown().await;
    }
}
