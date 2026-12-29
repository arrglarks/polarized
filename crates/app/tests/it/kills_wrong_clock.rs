//! A member whose clock is wrong costs itself and zKillboard another reader
//! at most, never the map's other members a kill (spec #382 §5, ADR 0020).
//! Whole installations on an in-memory network against one fake zKillboard.

use std::time::{Duration, SystemTime};

use crate::common::kill_world::{
    J150625, KillWorld, MINUTE, SECOND, connected, create, join, shows,
};
use crate::common::{Recorder, eventually, invite, own_address};
use polarized_app::Shell;
use polarized_app::topic::UiMapId;
use polarized_zkillboard::ZkillboardConfig;
use polarized_zkillboard::fake::{FakeKill, FakeZkillboard};

/// In milliseconds, as a clock is ahead.
const MINUTES: i64 = 60_000;
const SECONDS: i64 = 1_000;
const HOURS: i64 = 60 * MINUTES;

/// A, B and C on one map. B's clock is `ahead`, and C can only reach B, so all
/// that A reads for C comes through B.
struct Line {
    world: KillWorld,
    ahead: i64,
    map: UiMapId,
    a: Shell<Recorder>,
    b: Shell<Recorder>,
}

impl Line {
    /// Without C yet: see [`c`](Self::c). A has read kill 1.
    ///
    /// The random part of the wait after a 404 is fixed, and different for
    /// each, as they would ask at the same moments for ever otherwise.
    async fn new(ahead: i64) -> Self {
        let world = KillWorld::new().await;
        let a = world.reader("a", Duration::ZERO).await;
        let map = create(&a, "Chain").await;
        world.publish(1);
        world.run(20 * SECOND, [&a]).await;
        let b = reader(&world, "b", 10 * SECOND, SECOND).await;
        b.set_clock_ahead(ahead);
        join(&b, invite(&a, &map).await, &map, 1).await;
        Self {
            world,
            ahead,
            map,
            a,
            b,
        }
    }

    /// C joins by B's invite, while A is offline for a moment.
    async fn c(&mut self) -> Shell<Recorder> {
        let a = std::mem::replace(&mut self.a, self.world.other("nobody").await);
        let addr_a = own_address(&a, &self.map).await;
        a.shutdown().await;
        connected(&self.b, 0).await;
        let c = reader(&self.world, "c", 30 * SECOND, 2 * SECOND).await;
        join(&c, invite(&self.b, &self.map).await, &self.map, 1).await;
        let addr_c = own_address(&c, &self.map).await;
        self.world.network.keep_apart(&addr_a, &addr_c);
        self.a = self.world.reader("a", Duration::ZERO).await;
        connected(&self.a, 1).await;
        connected(&c, 1).await;
        c
    }

    /// Lets `time` pass. Gives how often A, B and C asked zKillboard.
    async fn run(&self, time: Duration, c: &Shell<Recorder>) -> [usize; 3] {
        let mut asked = [0; 3];
        for _ in 0..time.as_secs() {
            let once = self.world.run(SECOND, [&self.a, &self.b, c]).await;
            for (asked, once) in asked.iter_mut().zip(once) {
                *asked += once.len();
            }
            self.age();
        }
        asked
    }

    /// B looks for kills that are too old by its clock.
    fn age(&self) {
        let ahead = Duration::from_millis(self.ahead.unsigned_abs());
        self.b.age_kills_at(match self.ahead > 0 {
            true => self.world.now() + ahead,
            false => self.world.now() - ahead,
        });
    }

    async fn shut_down(self, c: Shell<Recorder>) {
        for shell in [self.a, self.b, c] {
            shell.shutdown().await;
        }
    }
}

async fn reader(
    world: &KillWorld,
    name: &str,
    spread: Duration,
    no_file_spread: Duration,
) -> Shell<Recorder> {
    let config = ZkillboardConfig {
        no_file_spread: Some(no_file_spread),
        ..world.zkillboard.config()
    };
    world.open(name, Some(config), spread).await
}

#[tokio::test]
async fn behind_a_slow_clock_nobody_misses_a_kill_and_one_reader_is_left() {
    // By B's clock, every kill is from 9 minutes later.
    let mut line = Line::new(-10 * MINUTES).await;
    let c = line.c().await;

    for id in 2..=12 {
        line.world.publish(id);
        line.run(MINUTE, &c).await;
    }

    for shell in [&line.a, &c] {
        shows(shell, 12, line.world.killed_at()).await;
    }
    let asked = line.run(MINUTE, &c).await;
    assert_eq!(asked.iter().filter(|n| **n > 0).count(), 1, "{asked:?}");

    // It goes on: C takes over with nothing missing once the others quit.
    line.world.publish(13);
    line.run(MINUTE, &c).await;
    let Line { world, a, b, .. } = line;
    a.shutdown().await;
    b.shutdown().await;
    world.publish(14);
    world.run(4 * MINUTE, [&c]).await;
    shows(&c, 14, world.killed_at()).await;
    c.shutdown().await;
}

#[tokio::test]
async fn behind_a_clock_that_is_only_just_too_slow_nobody_misses_a_kill_either() {
    // By B's clock, every kill is from 5 and a half minutes later: half a
    // minute more than it takes.
    let mut line = Line::new(-6 * MINUTES - 30 * SECONDS).await;
    let c = line.c().await;

    for id in 2..=12 {
        line.world.publish(id);
        line.run(MINUTE, &c).await;
    }

    for shell in [&line.a, &line.b, &c] {
        let held: u32 = shell.get_kills().systems.iter().map(|s| s.count).sum();
        assert_eq!(held, 12);
    }
    let asked = line.run(MINUTE, &c).await;
    assert_eq!(asked.iter().filter(|n| **n > 0).count(), 1, "{asked:?}");
    line.shut_down(c).await;
}

#[tokio::test]
async fn behind_a_slow_clock_that_reads_beside_another_reader_kills_keep_coming() {
    let mut line = Line::new(-10 * MINUTES).await;
    let c = line.c().await;
    // A always reads: it is alone on another map.
    create(&line.a, "Alone").await;
    line.a.set_active_map(line.map.clone()).await.unwrap();
    line.run(6 * MINUTE, &c).await;

    for id in 2..=15 {
        line.world.publish(id);
        line.run(30 * SECOND, &c).await;
        // At once, not only when B's turn comes again.
        shows(&c, id as u32, line.world.killed_at()).await;
    }
    line.shut_down(c).await;
}

#[tokio::test]
async fn behind_a_fast_clock_nobody_misses_a_kill_not_even_who_comes_late() {
    // By B's clock, kills are too old at an hour, or whatever their age.
    for ahead in [2 * HOURS, 4 * HOURS] {
        let mut line = Line::new(ahead).await;
        // Read, passed on, and long too old for B before C comes.
        let mut kill = FakeKill::new(2, J150625, line.world.now());
        kill.killed_at = line.world.started - 90 * MINUTE;
        line.world.zkillboard.publish(kill);
        for _ in 0..4 * 60 {
            line.world.run(SECOND, [&line.a, &line.b]).await;
            line.age();
        }
        let killed_at = line.world.killed_at();
        shows(&line.a, 2, killed_at).await;
        eventually("B to show only what is recent by its clock", || async {
            let shown: u32 = line.b.get_kills().systems.iter().map(|s| s.count).sum();
            (shown == u32::from(ahead < 3 * HOURS)).then_some(())
        })
        .await;

        let c = line.c().await;
        line.run(5 * SECOND, &c).await;
        shows(&c, 2, killed_at).await;
        for id in 3..=6 {
            line.world.publish(id);
            line.run(MINUTE, &c).await;
            shows(&c, id as u32, killed_at).await;
        }
        let asked = line.run(MINUTE, &c).await;
        assert_eq!(asked.iter().filter(|n| **n > 0).count(), 1, "{asked:?}");
        line.shut_down(c).await;
    }
}

/// A member that reads a zKillboard of its own, with a kill made up to be 5
/// minutes and 10 seconds in the future: just past what a right clock takes.
/// It joins by `invite` once it has read that.
async fn hostile(
    world: &KillWorld,
    invite: String,
    map: &UiMapId,
    peers: usize,
) -> Shell<Recorder> {
    let zkillboard = FakeZkillboard::start().await;
    let shell = world
        .open("hostile", Some(zkillboard.config()), Duration::ZERO)
        .await;
    create(&shell, "Alone").await;
    let mut made_up = FakeKill::new(1_000, J150625, world.now());
    made_up.killed_at = SystemTime::now() + 5 * MINUTE + 10 * SECOND;
    zkillboard.publish(made_up);
    for _ in 0..20 {
        shell.read_kills_at(world.now()).await;
        world.pass(SECOND);
    }
    join(&shell, invite, map, peers).await;
    shell
}

/// Which of `shells` ask zKillboard for something in a minute, after kills
/// have kept coming for a while. Not for longer: past a burst, what they
/// send each other waits in real time.
async fn readers_left<const N: usize>(
    world: &KillWorld,
    first_id: u64,
    shells: [&Shell<Recorder>; N],
) -> [bool; N] {
    for id in first_id..first_id + 10 {
        world.publish(id);
        world.run(MINUTE, shells).await;
    }
    world
        .run(MINUTE, shells)
        .await
        .map(|asked| !asked.is_empty())
}

#[tokio::test]
async fn a_kill_made_up_at_the_limit_leaves_one_reader_where_everyone_is_connected() {
    // Two take it, and two whose clocks are a little behind theirs don't.
    let world = KillWorld::new().await;
    let a = world.reader("a", Duration::ZERO).await;
    a.set_clock_ahead(30 * SECONDS);
    let map = create(&a, "Chain").await;
    world.publish(1);
    world.run(20 * SECOND, [&a]).await;
    let mut others = Vec::new();
    for (i, (name, ahead)) in [("b", 25), ("c", 0), ("d", -20)].into_iter().enumerate() {
        let i = i as u32 + 1;
        let shell = reader(&world, name, i * 15 * SECOND, i * SECOND).await;
        shell.set_clock_ahead(ahead * SECONDS);
        join(&shell, invite(&a, &map).await, &map, i as usize).await;
        others.push(shell);
    }
    let [b, c, d] = others.try_into().ok().unwrap();
    let hostile = hostile(&world, invite(&a, &map).await, &map, 4).await;
    let kills = async |shell: &Shell<Recorder>| -> u32 {
        world.settle().await;
        shell.get_kills().systems.iter().map(|s| s.count).sum()
    };
    let shown = [
        kills(&a).await,
        kills(&b).await,
        kills(&c).await,
        kills(&d).await,
    ];
    assert_eq!(shown, [2, 2, 1, 1], "who takes the made-up one");
    hostile.shutdown().await;

    let shells = [&a, &b, &c, &d];
    let reads = readers_left(&world, 2, shells).await;
    assert_eq!(reads.iter().filter(|reads| **reads).count(), 1, "{reads:?}");
    let shown = [
        kills(&a).await,
        kills(&b).await,
        kills(&c).await,
        kills(&d).await,
    ];
    assert_eq!(shown, [12, 12, 11, 11]);
    for shell in [a, b, c, d] {
        shell.shutdown().await;
    }
}
