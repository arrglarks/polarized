//! The members of a map share one reader of zKillboard's feed, and another
//! takes over when it stops (spec #382 §5, ADR 0020). Whole installations
//! on an in-memory network against one fake zKillboard, whose request log
//! says who reads.

use std::time::Duration;

use crate::common::kill_world::{
    J150625, KillWorld, MINUTE, SECOND, connected, create, feed, join, shows,
};
use crate::common::{Recorder, invite};
use polarized_app::Shell;
use polarized_app::topic::{FeedFailure, KillFeedState};
use polarized_zkillboard::ZkillboardConfig;
use polarized_zkillboard::fake::{FakeAnswer, FakeKill, FakeZkillboard};

const NOBODY_ASKED: [Option<u64>; 0] = [];

/// A map with two members, A and B, connected. A reads: it was alone on the
/// map at first. Both show kill 1. Gives the kill's number.
async fn a_reads_for_b(
    world: &KillWorld,
    spread: Duration,
) -> (Shell<Recorder>, Shell<Recorder>, u64) {
    let a = world.reader("a", spread).await;
    let map = create(&a, "Chain").await;
    let number = world.publish(1);
    world.run(20 * SECOND, [&a]).await;
    let b = world.reader("b", spread).await;
    join(&b, invite(&a, &map).await, &map, 1).await;
    for shell in [&a, &b] {
        shows(shell, 1, world.killed_at()).await;
    }
    (a, b, number)
}

async fn shut_down<const N: usize>(shells: [Shell<Recorder>; N]) {
    for shell in shells {
        shell.shutdown().await;
    }
}

#[tokio::test]
async fn one_member_reads_for_both_and_both_show_the_same_kills() {
    let world = KillWorld::new().await;
    let (a, b, _) = a_reads_for_b(&world, Duration::ZERO).await;

    for id in 2..=8 {
        let number = world.publish(id);
        let [by_a, by_b] = world.run(MINUTE, [&a, &b]).await;

        assert!(by_a.contains(&Some(number)), "{by_a:?}");
        assert_eq!(by_b, NOBODY_ASKED);
        shows(&a, id as u32, world.killed_at()).await;
        shows(&b, id as u32, world.killed_at()).await;
    }
    let latest_at = Some(world.killed_at());
    assert_eq!(feed(&a).await, KillFeedState::Reading { latest_at });
    assert_eq!(
        feed(&b).await,
        KillFeedState::FromAnotherMember { latest_at }
    );
    shut_down([a, b]).await;
}

#[tokio::test]
async fn when_the_reader_quits_another_takes_over_from_the_next_number() {
    let world = KillWorld::new().await;
    let (a, b, read) = a_reads_for_b(&world, 30 * SECOND).await;
    // B notes that A has just sent something.
    world.run(SECOND, [&a, &b]).await;
    a.shutdown().await;
    let sent_at = world.now() - SECOND;

    let next = world.publish(2);
    let latest_at = Some(world.killed_at());
    let [by_b] = world.run(119 * SECOND, [&b]).await;
    assert_eq!(by_b, NOBODY_ASKED);
    assert_eq!(
        feed(&b).await,
        KillFeedState::FromAnotherMember { latest_at }
    );
    let [by_b] = world.run(30 * SECOND, [&b]).await;
    assert_eq!(by_b, NOBODY_ASKED);
    let waiting = KillFeedState::NoNews {
        since: Some(sent_at.into()),
        reads_at: (sent_at + 150 * SECOND).into(),
    };
    assert_eq!(feed(&b).await, waiting);
    assert!(!b.get_kills().feed.danger);

    let [by_b] = world.run(3 * SECOND, [&b]).await;
    // It checks the number it heard, once.
    assert_eq!(by_b, [read, next, next + 1].map(Some));
    shows(&b, 2, world.killed_at()).await;
    assert_eq!(feed(&b).await, KillFeedState::Reading { latest_at });

    // A comes back. It leaves the reading to B, and gets what it missed.
    let a = world.reader("a", 30 * SECOND).await;
    connected(&a, 1).await;
    shows(&a, 2, world.killed_at()).await;
    for id in 3..=6 {
        world.publish(id);
        let [by_a, _] = world.run(MINUTE, [&a, &b]).await;
        assert_eq!(by_a, NOBODY_ASKED);
        shows(&a, id as u32, world.killed_at()).await;
    }
    shut_down([a, b]).await;
}

#[tokio::test]
async fn when_the_readers_requests_fail_another_takes_over_and_nothing_is_lost() {
    let refused = FakeAnswer::Blocked {
        status: 429,
        retry_after: "3600".into(),
    };
    for answer in [FakeAnswer::Status(503), refused] {
        let world = KillWorld::new().await;
        let (a, b, _) = a_reads_for_b(&world, Duration::ZERO).await;
        let mut taken_over = None;
        for second in 0..300 {
            // Three kills, a minute apart, while A can't read.
            if [10, 70, 130].contains(&second) {
                world.publish(2 + second / 60);
            }
            // Only A is refused: the two have different addresses.
            world.zkillboard.answer(answer.clone());
            world.step(&a).await;
            world.zkillboard.recover();
            if world.step(&b).await.is_some() {
                taken_over.get_or_insert(second);
            }
            world.pass(SECOND);
            tokio::time::sleep(Duration::from_millis(1)).await;

            // It says that no other member sends kills only while that's so.
            let state = a.get_kills().feed;
            let danger = matches!(
                state.state,
                KillFeedState::NotReached { .. } | KillFeedState::Blocked { .. }
            );
            assert_eq!(state.danger, danger);
            match second {
                20..120 => assert!(danger, "{second}: {state:?}"),
                _ if b.get_kills().systems[0].count == 4 => break,
                _ => {}
            }
        }

        let taken_over = taken_over.expect("B reads");
        assert!((110..=180).contains(&taken_over), "{taken_over}");
        for shell in [&a, &b] {
            shows(shell, 4, world.killed_at()).await;
        }
        let latest_at = Some(world.killed_at());
        assert_eq!(
            feed(&a).await,
            KillFeedState::FromAnotherMember { latest_at }
        );
        assert!(!a.get_kills().feed.danger);
        // zKillboard answers A again, but B is ahead.
        let [by_a, _] = world.run(MINUTE, [&a, &b]).await;
        assert_eq!(by_a, NOBODY_ASKED);
        shut_down([a, b]).await;
    }
}

#[tokio::test]
async fn when_nobody_gets_through_every_member_says_so() {
    let world = KillWorld::new().await;
    let (a, b, _) = a_reads_for_b(&world, Duration::ZERO).await;
    world.zkillboard.answer(FakeAnswer::Status(503));

    world.run(4 * MINUTE, [&a, &b]).await;

    for shell in [&a, &b] {
        let state = feed(shell).await;
        let KillFeedState::NotReached { failure, .. } = &state else {
            panic!("{state:?}");
        };
        assert_eq!(*failure, FeedFailure::Status { code: 503 });
        assert!(shell.get_kills().feed.danger);
    }
    shut_down([a, b]).await;
}

#[tokio::test]
async fn two_that_start_at_once_end_up_as_one_reader() {
    // B's turn comes while A looks for the first recent kill.
    for apart in [SECOND, 3 * SECOND] {
        let world = KillWorld::new().await;
        let a = world.other("a").await;
        let map = create(&a, "Chain").await;
        let b = world.other("b").await;
        join(&b, invite(&a, &map).await, &map, 1).await;
        shut_down([a, b]).await;
        for id in 1..=5 {
            world.publish(id);
        }

        let a = world.reader("a", Duration::ZERO).await;
        let b = world.reader("b", apart).await;
        connected(&a, 1).await;
        let [by_a, by_b] = world.run(119 * SECOND, [&a, &b]).await;
        assert_eq!((by_a, by_b), (vec![], vec![]), "both wait");

        let [by_a, by_b] = world.run(MINUTE, [&a, &b]).await;
        assert!(!by_a.is_empty() && !by_b.is_empty(), "both start");
        for id in 6..=8 {
            world.publish(id);
            world.run(20 * SECOND, [&a, &b]).await;
            shows(&a, id as u32, world.killed_at()).await;
            shows(&b, id as u32, world.killed_at()).await;
        }

        let [by_a, by_b] = world.run(MINUTE, [&a, &b]).await;
        assert!(by_a.is_empty() != by_b.is_empty(), "{by_a:?}, {by_b:?}");
        shut_down([a, b]).await;
    }
}

#[tokio::test]
async fn two_that_read_in_step_end_up_as_one_and_no_kill_is_lost() {
    let world = KillWorld::new().await;
    let a = world.other("a").await;
    let map = create(&a, "Chain").await;
    let b = world.other("b").await;
    join(&b, invite(&a, &map).await, &map, 1).await;
    shut_down([a, b]).await;
    let mut newest = 0;
    for id in 1..=5 {
        newest = world.publish(id);
    }

    // They start in the same second. B's random part of the wait after a 404
    // is a second longer than A's.
    let a = world.reader("a", Duration::ZERO).await;
    let config = ZkillboardConfig {
        no_file_spread: Some(SECOND),
        ..world.zkillboard.config()
    };
    let b = world.open("b", Some(config), Duration::ZERO).await;
    connected(&a, 1).await;
    let [by_a, by_b] = world.run(140 * SECOND, [&a, &b]).await;
    let until_404 = |asked: &[Option<u64>]| {
        let end = asked.iter().position(|n| *n == Some(newest + 1));
        asked[..=end.expect("it caught up")].to_vec()
    };
    assert_eq!(until_404(&by_a), until_404(&by_b), "in step");

    for id in 6..=11 {
        world.publish(id);
        world.run(20 * SECOND, [&a, &b]).await;
        for shell in [&a, &b] {
            shows(shell, id as u32, world.killed_at()).await;
        }
    }
    let [by_a, by_b] = world.run(MINUTE, [&a, &b]).await;
    assert!(by_a.is_empty() != by_b.is_empty(), "{by_a:?}, {by_b:?}");
    shut_down([a, b]).await;
}

#[tokio::test]
async fn a_reader_far_behind_stops_when_it_hears_a_higher_number_and_misses_nothing() {
    let world = KillWorld::new().await;
    // A also has a map of its own, so it always reads.
    let a = world.reader("a", Duration::ZERO).await;
    let map = create(&a, "Chain").await;
    create(&a, "Alone").await;
    let b = world.reader("b", Duration::ZERO).await;
    join(&b, invite(&a, &map).await, &map, 1).await;
    a.set_active_map(map).await.unwrap();
    // Two hours of kills, all of them recent.
    let mut newest = 0;
    for id in 1..=40 {
        let mut kill = FakeKill::new(id, J150625, world.started - (160 - 3 * id as u32) * MINUTE);
        kill.killed_at = world.started - 170 * MINUTE + id as u32 * SECOND;
        newest = world.zkillboard.publish(kill);
    }
    let latest_at = (world.started - 170 * MINUTE + 40 * SECOND).into();

    // B's turn comes, and it reads a few before A starts.
    let [by_b] = world.run(142 * SECOND, [&b]).await;
    let got_to = by_b.last().copied().flatten().unwrap();
    assert!(got_to < newest - 10, "{by_b:?}");
    assert!(matches!(feed(&b).await, KillFeedState::CatchingUp { .. }));
    world.run(MINUTE, [&a]).await;
    shows(&b, 40, latest_at).await;

    let [by_b] = world.run(MINUTE, [&b]).await;
    assert_eq!(by_b, NOBODY_ASKED);
    let latest_at = Some(latest_at);
    assert_eq!(
        feed(&b).await,
        KillFeedState::FromAnotherMember { latest_at }
    );
    shut_down([a, b]).await;
}

#[tokio::test]
async fn a_made_up_number_is_checked_once_and_ignored_even_after_it_was_passed_on() {
    let made_up = u64::MAX;
    let world = KillWorld::new().await;
    // The liar reads a feed of its own, which has that number.
    let lies = FakeZkillboard::start().await;
    let mut kill = FakeKill::new(99, J150625, world.started);
    kill.killed_at = world.started - MINUTE;
    lies.publish_as(made_up, kill);
    let liar = world
        .open("liar", Some(lies.config()), Duration::ZERO)
        .await;
    let map = create(&liar, "Chain").await;
    world.publish(1);
    // Alone on its map, it reads at once.
    for _ in 0..30 {
        liar.read_kills_at(world.now()).await;
        world.pass(SECOND);
    }

    // A hears it from the liar, which then quits, and B hears it from A.
    let a = world.reader("a", Duration::ZERO).await;
    join(&a, invite(&liar, &map).await, &map, 1).await;
    shows(&a, 1, world.killed_at()).await;
    world.run(SECOND, [&a]).await;
    liar.shutdown().await;
    let b = world.reader("b", 30 * SECOND).await;
    join(&b, invite(&a, &map).await, &map, 1).await;
    shows(&b, 1, world.killed_at()).await;

    // It costs one wait. Then each looks it up, and reads on without it.
    let [by_a, by_b] = world.run(119 * SECOND, [&a, &b]).await;
    assert_eq!((by_a, by_b), (vec![], vec![]));
    let [by_a, by_b] = world.run(2 * MINUTE, [&a, &b]).await;
    for asked in [&by_a, &by_b] {
        assert_eq!(asked[0], Some(made_up), "{asked:?}");
        let times = asked.iter().filter(|n| **n == Some(made_up)).count();
        assert_eq!(times, 1);
    }
    for shell in [&a, &b] {
        shows(shell, 2, world.killed_at()).await;
    }

    // Another that believes in it joins, and both hear it again.
    let c = world.open("c", Some(lies.config()), Duration::ZERO).await;
    create(&c, "Alone").await;
    for _ in 0..30 {
        c.read_kills_at(world.now()).await;
        world.run(SECOND, [&a, &b]).await;
    }
    join(&c, invite(&a, &map).await, &map, 2).await;
    for id in 3..=7 {
        world.publish(id);
        world.run(MINUTE, [&a, &b]).await;
        for shell in [&a, &b, &c] {
            shows(shell, id as u32, world.killed_at()).await;
        }
    }
    let [by_a, by_b] = world.run(MINUTE, [&a, &b]).await;
    let asked = [by_a.clone(), by_b.clone()].concat();
    assert!(!asked.contains(&Some(made_up)));
    assert!(by_a.is_empty() != by_b.is_empty(), "{by_a:?}, {by_b:?}");
    shut_down([a, b, c]).await;
}

#[tokio::test]
async fn one_read_goes_on_from_the_lowest_number_of_the_maps_that_need_it() {
    let world = KillWorld::new().await;
    // Two maps, each with a reader of its own, which B is in both of.
    let first = world.reader("first", Duration::ZERO).await;
    let one = create(&first, "One").await;
    world.step(&first).await;
    let second = world.reader("second", Duration::ZERO).await;
    let two = create(&second, "Two").await;
    world.step(&second).await;
    let b = world.reader("b", Duration::ZERO).await;
    join(&b, invite(&second, &two).await, &two, 1).await;
    join(&b, invite(&first, &one).await, &one, 1).await;
    let low = world.publish(1);
    let [_, _, by_b] = world.run(20 * SECOND, [&first, &second, &b]).await;
    assert_eq!(by_b, NOBODY_ASKED);
    shows(&b, 1, world.killed_at()).await;

    // The first map's reader quits, and the other's reads two more.
    first.shutdown().await;
    world.publish(2);
    let high = world.publish(3);
    let [_, by_b] = world.run(20 * SECOND, [&second, &b]).await;
    assert_eq!(by_b, NOBODY_ASKED);
    b.set_active_map(two.clone()).await.unwrap();
    shows(&b, 3, world.killed_at()).await;
    b.set_active_map(one.clone()).await.unwrap();
    shows(&b, 1, world.killed_at()).await;
    second.shutdown().await;

    // B's turn to read for the first comes first, from that map's number.
    let [by_b] = world.run(2 * MINUTE, [&b]).await;
    assert_eq!(by_b[..3], [low, low + 1, high].map(Some));
    shows(&b, 3, world.killed_at()).await;
    // Its turn for the other changes nothing: that has them all.
    let next = world.publish(4);
    let [by_b] = world.run(MINUTE, [&b]).await;
    assert!(
        by_b.iter().all(|n| [next, next + 1].map(Some).contains(n)),
        "{by_b:?}"
    );
    for map in [one, two] {
        b.set_active_map(map).await.unwrap();
        shows(&b, 4, world.killed_at()).await;
    }
    b.shutdown().await;
}

#[tokio::test]
async fn it_goes_back_for_a_map_that_missed_what_another_already_had() {
    let world = KillWorld::new().await;
    let first = world.reader("first", Duration::ZERO).await;
    let one = create(&first, "One").await;
    world.step(&first).await;
    let second = world.reader("second", Duration::ZERO).await;
    let two = create(&second, "Two").await;
    world.step(&second).await;
    let b = world.reader("b", Duration::ZERO).await;
    join(&b, invite(&second, &two).await, &two, 1).await;
    join(&b, invite(&first, &one).await, &one, 1).await;
    let low = world.publish(1);
    world.run(20 * SECOND, [&first, &second, &b]).await;
    shows(&b, 1, world.killed_at()).await;

    // This time the first map's reader gets further than the other's.
    second.shutdown().await;
    world.publish(2);
    let high = world.publish(3);
    let [_, by_b] = world.run(100 * SECOND, [&first, &b]).await;
    assert_eq!(by_b, NOBODY_ASKED);
    shows(&b, 3, world.killed_at()).await;

    // B reads for the second only. What it reads reaches both, and the
    // first's reader stops once B is ahead.
    let [by_first, by_b] = world.run(MINUTE, [&first, &b]).await;
    assert_eq!(by_b[..3], [low, low + 1, high].map(Some));
    assert!(!by_first.is_empty());
    b.set_active_map(two).await.unwrap();
    shows(&b, 3, world.killed_at()).await;
    shut_down([first, b]).await;
}

#[tokio::test]
async fn starting_up_it_waits_unless_a_map_has_no_other_member() {
    let world = KillWorld::new().await;
    let a = world.other("a").await;
    let map = create(&a, "Chain").await;
    let b = world.other("b").await;
    join(&b, invite(&a, &map).await, &map, 1).await;
    shut_down([a, b]).await;
    world.publish(1);

    // A stays offline, but it could come back.
    let b = world.reader("b", 60 * SECOND).await;
    let started = world.now();
    let [by_b] = world.run(179 * SECOND, [&b]).await;
    assert_eq!(by_b, NOBODY_ASKED);
    let waiting = KillFeedState::NoNews {
        since: None,
        reads_at: (started + 3 * MINUTE).into(),
    };
    assert_eq!(feed(&b).await, waiting);
    // With no number to go by, it goes back 3 hours.
    let [by_b] = world.run(20 * SECOND, [&b]).await;
    assert_eq!(by_b[0], None, "the pointer");
    shows(&b, 1, world.killed_at()).await;

    // With a map of its own it reads at once, and for the other map too.
    create(&b, "Alone").await;
    b.shutdown().await;
    let b = world.reader("b", 60 * SECOND).await;
    let [by_b] = world.run(20 * SECOND, [&b]).await;
    assert_eq!(by_b[0], None);
    b.set_active_map(map).await.unwrap();
    shows(&b, 1, world.killed_at()).await;
    b.shutdown().await;
}

#[tokio::test]
async fn a_number_from_over_3_hours_ago_is_no_place_to_go_on_from() {
    let world = KillWorld::new().await;
    let (a, b, _) = a_reads_for_b(&world, Duration::ZERO).await;
    world.run(SECOND, [&a, &b]).await;
    a.shutdown().await;
    // Nobody reads for 4 hours, as B's computer sleeps.
    world.pass(60 * MINUTE);
    world.publish(2);
    world.pass(170 * MINUTE);
    let recent = FakeKill::new(3, J150625, world.now());
    let number = world.zkillboard.publish(recent);
    world.pass(10 * MINUTE);

    let [by_b] = world.run(119 * SECOND, [&b]).await;
    assert_eq!(by_b, NOBODY_ASKED);
    let [by_b] = world.run(MINUTE, [&b]).await;

    assert!(by_b.contains(&None), "the pointer: {by_b:?}");
    assert!(by_b.contains(&Some(number)));
    b.shutdown().await;
}

#[tokio::test]
async fn after_sleeping_a_computer_waits_to_hear_from_the_others_again() {
    let world = KillWorld::new().await;
    let (a, b, _) = a_reads_for_b(&world, Duration::ZERO).await;
    world.run(SECOND, [&a, &b]).await;

    // Only B sleeps. What A sent meanwhile gets there when it wakes up.
    for id in 2..=4 {
        world.publish(id);
        world.run(3 * MINUTE, [&a]).await;
    }
    let [_, by_b] = world.run(110 * SECOND, [&a, &b]).await;
    assert_eq!(by_b, NOBODY_ASKED);
    shows(&b, 4, world.killed_at()).await;

    // Both sleep, and A doesn't wake up again.
    a.shutdown().await;
    world.pass(30 * MINUTE);
    world.publish(5);
    let [by_b] = world.run(2 * MINUTE, [&b]).await;
    assert_eq!(by_b, NOBODY_ASKED);
    world.run(20 * SECOND, [&b]).await;
    shows(&b, 5, world.killed_at()).await;
    b.shutdown().await;
}
