//! When an installation reads zKillboard's feed (spec #382 §5, ADR 0020),
//! with peers driven by hand that send what no honest member would, or at
//! a moment a whole installation wouldn't. Whole installations taking
//! turns are tested in `polarized-app`.

mod common;

use std::cell::Cell;
use std::time::{Duration, SystemTime};

use common::{
    Dirs, FakePeer, Kind, Node, ScriptedFeed, eventually, name, timestamp, wait_for_peer,
};
use polarized_core::{Kill, KillmailId, SystemId};
use polarized_net::{KillNews, PeerMsg};
use polarized_runtime::kill_feed::{FeedState, KillFeed, Start};
use polarized_runtime::{
    KillReader, KillSource, Member, MemoryNetwork, NO_NEWS_AFTER, WAIT_SPREAD,
};

const SECOND: Duration = Duration::from_secs(1);
const MINUTE: Duration = Duration::from_secs(60);

/// Kill `id`, a minute old.
fn kill(id: u64) -> Kill {
    kill_from(id, MINUTE)
}

fn kill_from(id: u64, ago: Duration) -> Kill {
    let since = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH);
    let now = SystemTime::UNIX_EPOCH + Duration::from_secs(since.unwrap().as_secs());
    Kill {
        id: KillmailId(id),
        system: SystemId(31_001_827),
        killed_at: timestamp(now - ago),
        ship_type: 587,
        npc_only: false,
        isk: None,
    }
}

fn news(kills: &[Kill], number: Option<u64>) -> PeerMsg {
    PeerMsg::Kills(KillNews {
        kills: kills.to_vec(),
        number,
    })
}

/// The next kill message to `peer`: the kills' IDs and the number.
async fn next_kills(peer: &mut FakePeer) -> (Vec<u64>, Option<u64>) {
    loop {
        if let PeerMsg::Kills(news) = peer.reader.read().await.unwrap() {
            let ids = news.kills.iter().map(|k| k.id.0).collect();
            return (ids, news.number);
        }
    }
}

/// One installation that reads a scripted feed, at a time of the test's own.
struct Reading {
    node: Node,
    feed: ScriptedFeed,
    reader: KillReader,
    now: Cell<SystemTime>,
}

impl Reading {
    async fn new(network: &MemoryNetwork, dirs: &Dirs) -> Self {
        let feed = ScriptedFeed::default();
        Self {
            node: Node::open(network, dirs, "a").await,
            reader: KillReader::new(feed.clone()).with_spread(Duration::ZERO),
            feed,
            now: Cell::new(SystemTime::now()),
        }
    }

    async fn map(&self, map: &str) -> Member {
        self.node.installation.create_map(name(map)).await.unwrap()
    }

    fn publish(&self, kills: impl IntoIterator<Item = u64>) {
        for id in kills {
            self.feed.publish(kill(id), self.now.get());
        }
    }

    /// Lets `time` pass, a step a second.
    async fn run(&self, time: Duration) {
        for _ in 0..time.as_secs() {
            self.reader
                .step(&self.node.installation, self.now.get())
                .await;
            self.now.set(self.now.get() + SECOND);
        }
    }

    /// Lets `time` pass with kills switched off.
    fn rest(&self, time: Duration) {
        for _ in 0..time.as_secs() {
            self.reader.rest(&self.node.installation, self.now.get());
            self.now.set(self.now.get() + SECOND);
        }
    }
}

/// A peer driven by hand, connected to `map`.
async fn connect(network: &MemoryNetwork, map: &Member, nickname: &str) -> FakePeer {
    let peer = FakePeer::connect(network, map, nickname).await;
    wait_for_peer(map, &peer.addr, Kind::Connected).await;
    peer
}

async fn hears(map: &Member, number: u64) {
    eventually(&format!("number {number}"), || async {
        map.kills().borrow().heard_number() == Some(number)
    })
    .await;
}

fn held(map: &Member) -> Vec<u64> {
    let mut ids: Vec<u64> = map.kills().borrow().iter().map(|k| k.id.0).collect();
    ids.sort();
    ids
}

#[tokio::test(start_paused = true)]
async fn only_a_higher_number_than_its_own_stops_a_reader() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let a = Reading::new(&network, &dirs).await;
    let map = a.map("Chain").await;
    a.publish(1..=5);
    a.run(10 * SECOND).await;
    let mut peer = connect(&network, &map, "peer").await;

    for number in [3, 5] {
        peer.send_msg(&news(&[], Some(number))).await;
        hears(&map, number).await;
        a.run(3 * SECOND).await;
        assert_eq!(a.feed.state(), FeedState::Reading, "{number}");
    }
    peer.send_msg(&news(&[], Some(6))).await;
    hears(&map, 6).await;
    a.run(SECOND).await;

    assert_eq!(a.feed.state(), FeedState::Stopped);
    assert_eq!(a.reader.source(&map), KillSource::AnotherMember);
}

#[tokio::test(start_paused = true)]
async fn the_wait_counts_from_the_last_rise_and_kills_alone_dont_put_it_off() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let a = Reading::new(&network, &dirs).await;
    let map = a.map("Chain").await;
    let mut peer = connect(&network, &map, "peer").await;
    a.publish(1..=9);
    a.run(MINUTE).await;
    peer.send_msg(&news(&[kill(7)], Some(7))).await;
    hears(&map, 7).await;
    a.run(100 * SECOND).await;

    // The same number again, a lower one and none at all.
    for (id, number) in [(20, Some(7)), (21, Some(4)), (22, None)] {
        peer.send_msg(&news(&[kill(id)], number)).await;
        eventually("the kill", || async { held(&map).contains(&id) }).await;
    }
    a.run(20 * SECOND).await;
    assert_eq!(a.feed.starts(), []);
    assert_eq!(a.reader.source(&map), KillSource::AnotherMember);
    a.run(SECOND).await;
    assert_eq!(a.feed.starts(), [Start::After(7)]);

    a.run(5 * SECOND).await;
    assert_eq!(held(&map), [7, 8, 9, 20, 21, 22]);
}

#[tokio::test(start_paused = true)]
async fn it_never_says_nobody_sends_kills_while_someone_does() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let a = Reading::new(&network, &dirs).await;
    let map = a.map("Chain").await;
    a.publish(1..=5);
    a.run(10 * SECOND).await;
    let mut peer = connect(&network, &map, "peer").await;
    a.feed.fail(true);
    a.run(MINUTE).await;
    let not_reached = |source: &KillSource| {
        matches!(
            source,
            KillSource::ThisInstallation(FeedState::Failing { .. })
        )
    };
    assert!(not_reached(&a.reader.source(&map)));

    // From one that catches up, behind this installation: no number says so.
    peer.send_msg(&news(&[kill(30)], None)).await;
    eventually("the kill", || async { held(&map).contains(&30) }).await;
    // At once, before the next step.
    assert_eq!(a.reader.source(&map), KillSource::AnotherMember);
    a.run(NO_NEWS_AFTER).await;
    assert_eq!(a.reader.source(&map), KillSource::AnotherMember);
    a.run(SECOND).await;
    assert!(not_reached(&a.reader.source(&map)));

    // An impossible kill is as good as none.
    peer.send_msg(&news(&[kill_from(31, 9 * 60 * MINUTE)], None))
        .await;
    peer.send_msg(&news(&[], Some(2))).await;
    hears(&map, 2).await;
    a.run(3 * MINUTE).await;
    peer.send_msg(&news(&[kill_from(32, 9 * 60 * MINUTE)], None))
        .await;
    tokio::time::sleep(SECOND).await;
    assert!(not_reached(&a.reader.source(&map)));

    // Reading again, it does so itself, whatever else comes.
    a.feed.fail(false);
    a.run(SECOND).await;
    peer.send_msg(&news(&[kill(33)], None)).await;
    eventually("the kill", || async { held(&map).contains(&33) }).await;
    let reading = KillSource::ThisInstallation(FeedState::Reading);
    assert_eq!(a.reader.source(&map), reading);
}

#[tokio::test(start_paused = true)]
async fn after_a_made_up_number_real_ones_are_sent_to_those_who_have_it() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let a = Reading::new(&network, &dirs).await;
    let map = a.map("Chain").await;
    a.publish(1..=3);
    a.run(5 * SECOND).await;
    let mut liar = connect(&network, &map, "liar").await;
    let mut other = connect(&network, &map, "other").await;
    for peer in [&mut liar, &mut other] {
        assert_eq!(next_kills(peer).await, (vec![3, 2, 1], Some(3)));
    }

    liar.send_msg(&news(&[], Some(u64::MAX))).await;
    assert_eq!(next_kills(&mut other).await, (vec![], Some(u64::MAX)));
    hears(&map, u64::MAX).await;
    a.run(SECOND).await;
    assert_eq!(a.feed.state(), FeedState::Stopped);
    a.publish([4]);
    a.run(125 * SECOND).await;

    // Checked once, dropped, and on from its own last number.
    let after = [Start::Recent, Start::After(u64::MAX), Start::At(4)];
    assert_eq!(a.feed.starts(), after);
    assert_eq!(map.kills().borrow().heard_number(), None);
    for peer in [&mut liar, &mut other] {
        let mut got = next_kills(peer).await;
        if got.0.is_empty() {
            got = next_kills(peer).await;
        }
        assert_eq!(got, (vec![4], Some(4)));
    }

    // Heard again, from either, it is nothing to this member.
    liar.send_msg(&news(&[], Some(u64::MAX))).await;
    other.send_msg(&news(&[kill(40)], Some(u64::MAX))).await;
    eventually("the kill", || async { held(&map).contains(&40) }).await;
    a.publish([5]);
    a.run(3 * MINUTE).await;
    assert_eq!(a.feed.starts(), after);
    assert_eq!(next_kills(&mut liar).await, (vec![40], None));
    assert_eq!(next_kills(&mut liar).await, (vec![5], Some(5)));
    assert_eq!(next_kills(&mut other).await, (vec![5], Some(5)));
}

#[tokio::test(start_paused = true)]
async fn a_higher_made_up_number_that_comes_during_the_check_is_another_wait() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let a = Reading::new(&network, &dirs).await;
    let map = a.map("Chain").await;
    let mut liar = connect(&network, &map, "liar").await;
    a.publish(1..=3);
    liar.send_msg(&news(&[], Some(1000))).await;
    hears(&map, 1000).await;
    a.run(120 * SECOND).await;

    let release = a.feed.hold();
    tokio::join!(a.run(SECOND), async {
        liar.send_msg(&news(&[], Some(2000))).await;
        hears(&map, 2000).await;
        release.send(()).unwrap();
    });
    a.run(100 * SECOND).await;
    assert_eq!(a.feed.state(), FeedState::Stopped);
    a.run(30 * SECOND).await;

    assert_eq!(a.feed.starts().last(), Some(&Start::Recent));
    assert_eq!(held(&map), [1, 2, 3]);
}

#[tokio::test(start_paused = true)]
async fn a_number_that_comes_while_zkillboard_says_there_is_none_isnt_made_up() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let a = Reading::new(&network, &dirs).await;
    let map = a.map("Chain").await;
    a.publish(1..=3);
    a.run(5 * SECOND).await;
    let mut peer = connect(&network, &map, "peer").await;

    // The peer asks for number 4 just after this installation did, and
    // finds it.
    let release = a.feed.hold();
    tokio::join!(a.run(SECOND), async {
        peer.send_msg(&news(&[kill(4)], Some(4))).await;
        hears(&map, 4).await;
        release.send(()).unwrap();
    });
    a.run(SECOND).await;

    assert_eq!(map.kills().borrow().heard_number(), Some(4));
    assert_eq!(a.feed.state(), FeedState::Stopped);
}

#[tokio::test(start_paused = true)]
async fn a_member_that_reads_anyway_drops_a_made_up_number_too() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let a = Reading::new(&network, &dirs).await;
    let map = a.map("Chain").await;
    // It reads for this one all along.
    a.map("Alone").await;
    a.publish(1..=3);
    a.run(5 * SECOND).await;
    let mut peer = connect(&network, &map, "peer").await;
    assert_eq!(next_kills(&mut peer).await, (vec![3, 2, 1], Some(3)));

    peer.send_msg(&news(&[], Some(1_000_000))).await;
    hears(&map, 1_000_000).await;
    a.run(3 * MINUTE).await;
    a.publish([4]);
    a.run(5 * SECOND).await;

    // Or the peer would never hear a number, and would go on reading too.
    let mut got = next_kills(&mut peer).await;
    if got.0.is_empty() {
        got = next_kills(&mut peer).await;
    }
    assert_eq!(got, (vec![4], Some(4)));
    assert_eq!(a.feed.starts(), [Start::Recent]);
}

/// Two maps, with one peer each. This installation reads for the first from
/// number 5 on, which it heard there, while the second's peer got to 2.
async fn a_gap(network: &MemoryNetwork, a: &Reading) -> ([Member; 2], [FakePeer; 2]) {
    let maps = [a.map("One").await, a.map("Two").await];
    let mut one = connect(network, &maps[0], "one").await;
    let mut two = connect(network, &maps[1], "two").await;
    a.run(SECOND).await;
    one.send_msg(&news(&[], Some(5))).await;
    hears(&maps[0], 5).await;
    a.run(100 * SECOND).await;
    two.send_msg(&news(&[], Some(2))).await;
    hears(&maps[1], 2).await;
    a.publish(1..=7);
    a.run(25 * SECOND).await;
    (maps, [one, two])
}

#[tokio::test(start_paused = true)]
async fn a_map_with_a_gap_gets_the_kills_without_the_number_until_it_is_filled() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let a = Reading::new(&network, &dirs).await;
    let (maps, [mut one, mut two]) = a_gap(&network, &a).await;
    assert_eq!(a.feed.starts(), [Start::After(5)]);
    assert_eq!(next_kills(&mut one).await.1, Some(7));
    // Its peer would stop at 2 if it heard 7, and nobody would read 3 to 5.
    assert_eq!(next_kills(&mut two).await, (vec![7, 6], None));
    assert_eq!(held(&maps[1]), [6, 7]);

    // The peer stops, so this installation goes back for them.
    a.run(110 * SECOND).await;
    assert_eq!(a.feed.starts(), [Start::After(5), Start::After(2)]);
    assert_eq!(held(&maps[1]), [3, 4, 5, 6, 7]);
    let (kills, number) = next_kills(&mut two).await;
    assert_eq!((kills.iter().max(), number), (Some(&5), Some(7)));
}

#[tokio::test(start_paused = true)]
async fn a_made_up_number_doesnt_hide_a_gap() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let a = Reading::new(&network, &dirs).await;
    let maps = [a.map("One").await, a.map("Two").await];
    let mut one = connect(&network, &maps[0], "one").await;
    let mut two = connect(&network, &maps[1], "two").await;
    a.run(SECOND).await;
    one.send_msg(&news(&[], Some(5))).await;
    hears(&maps[0], 5).await;
    a.run(100 * SECOND).await;
    // It would have every kill, if that were so.
    two.send_msg(&news(&[kill(1), kill(2)], Some(1_000_000)))
        .await;
    hears(&maps[1], 1_000_000).await;
    a.publish(1..=7);
    a.run(25 * SECOND).await;
    assert_eq!(a.feed.starts(), [Start::After(5)]);
    assert_eq!(held(&maps[1]), [1, 2, 6, 7]);

    // The number turns out to be made up, and the kills to be missing.
    a.run(3 * MINUTE).await;
    assert_eq!(held(&maps[1]), [1, 2, 3, 4, 5, 6, 7]);
    assert_eq!(maps[1].kills().borrow().number(), Some(7));
}

#[tokio::test(start_paused = true)]
async fn waiting_after_someone_elses_number_doesnt_make_its_own_last_one_recent() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let a = Reading::new(&network, &dirs).await;
    let map = a.map("Chain").await;
    a.publish(1..=3);
    a.run(10 * SECOND).await;
    let mut peer = connect(&network, &map, "peer").await;
    a.publish(4..=10);
    peer.send_msg(&news(&[], Some(10))).await;
    hears(&map, 10).await;
    a.run(SECOND).await;
    assert_eq!(a.feed.state(), FeedState::Stopped);
    a.now.set(a.now.get() + 26 * 60 * MINUTE);

    // It takes over after 10, which has no next one yet. By now 4 can be
    // gone, and nothing would say so.
    a.run(125 * SECOND).await;
    assert_eq!(a.feed.starts().last(), Some(&Start::After(10)));
    a.map("Later").await;
    a.run(SECOND).await;

    assert_eq!(a.feed.starts().last(), Some(&Start::Recent));
}

#[tokio::test(start_paused = true)]
async fn it_reads_on_for_a_map_whose_reader_it_has_stopped() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let a = Reading::new(&network, &dirs).await;
    let maps = [a.map("One").await, a.map("Two").await];
    let mut one = connect(&network, &maps[0], "one").await;
    let mut two = connect(&network, &maps[1], "two").await;
    a.publish(1..=9);
    a.run(MINUTE).await;
    two.send_msg(&news(&[], Some(5))).await;
    hears(&maps[1], 5).await;
    // It starts for the first map, and the second's reader hears that it is
    // ahead.
    a.run(70 * SECOND).await;
    assert_eq!(a.feed.starts(), [Start::Recent]);
    assert_eq!(next_kills(&mut two).await.1, Some(9));

    // Someone gets ahead of it in the first map only.
    one.send_msg(&news(&[], Some(10))).await;
    hears(&maps[0], 10).await;
    a.publish([10, 11]);
    a.run(5 * SECOND).await;

    assert_eq!(a.feed.state(), FeedState::Reading);
    assert_eq!(held(&maps[1]).last(), Some(&11));
}

#[tokio::test(start_paused = true)]
async fn a_map_created_during_a_gap_gets_the_recent_kills_read_for_it() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let a = Reading::new(&network, &dirs).await;
    let _others = a_gap(&network, &a).await;

    let later = a.map("Later").await;
    assert_eq!(held(&later), [6, 7]);
    a.run(10 * SECOND).await;

    assert_eq!(a.feed.starts().last(), Some(&Start::Recent));
    assert_eq!(held(&later), [1, 2, 3, 4, 5, 6, 7]);
}

#[tokio::test(start_paused = true)]
async fn the_random_part_of_the_wait_is_at_most_a_minute_and_not_always_the_same() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let a = Reading::new(&network, &dirs).await;
    let map = a.map("Chain").await;
    let _peer = connect(&network, &map, "peer").await;
    let start = a.now.get();

    let mut waits = std::collections::BTreeSet::new();
    for _ in 0..50 {
        let reader = KillReader::new(ScriptedFeed::default());
        reader.step(&a.node.installation, start).await;
        let KillSource::NoNews { since, reads_at } = reader.source(&map) else {
            panic!("{:?}", reader.source(&map));
        };
        assert_eq!(since, None);
        waits.insert(reads_at.duration_since(start).unwrap());
    }

    assert!(waits.len() > 25, "{waits:?}");
    assert!(*waits.first().unwrap() >= NO_NEWS_AFTER);
    assert!(*waits.last().unwrap() <= NO_NEWS_AFTER + WAIT_SPREAD);
}

#[tokio::test(start_paused = true)]
async fn at_rest_it_reads_nothing_and_alone_it_reads_on_at_once_after_it() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let a = Reading::new(&network, &dirs).await;
    let map = a.map("Chain").await;
    a.publish(1..=2);
    a.run(10 * SECOND).await;
    assert_eq!(held(&map), [1, 2]);

    a.publish(3..=4);
    a.rest(5 * MINUTE);

    assert_eq!(a.feed.state(), FeedState::Stopped);
    assert_eq!(held(&map), [1, 2]);
    // Nobody else could be sending any, so it doesn't say it waits for them.
    let stopped = KillSource::ThisInstallation(FeedState::Stopped);
    assert_eq!(a.reader.source(&map), stopped);
    a.run(SECOND).await;
    assert_eq!(a.feed.state(), FeedState::Reading);
    a.run(5 * SECOND).await;
    assert_eq!(held(&map), [1, 2, 3, 4]);
}

#[tokio::test(start_paused = true)]
async fn after_a_rest_it_waits_for_the_others_as_when_it_starts_up() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let a = Reading::new(&network, &dirs).await;
    let map = a.map("Chain").await;
    a.publish(1..=9);
    a.run(10 * SECOND).await;
    let mut peer = connect(&network, &map, "peer").await;

    a.rest(MINUTE);
    peer.send_msg(&news(&[kill(10)], Some(10))).await;
    hears(&map, 10).await;
    let heard_at = a.now.get();
    a.rest(5 * MINUTE);

    // The last message is long ago, and it says so.
    let switched_on = a.now.get();
    a.run(NO_NEWS_AFTER - SECOND).await;
    let KillSource::NoNews { since, reads_at } = a.reader.source(&map) else {
        panic!("{:?}", a.reader.source(&map));
    };
    assert_eq!(since, Some(heard_at));
    let waited = reads_at.duration_since(switched_on).unwrap();
    assert!(waited.abs_diff(NO_NEWS_AFTER) <= SECOND, "{waited:?}");
    assert_eq!(a.feed.state(), FeedState::Stopped);
    a.run(3 * SECOND).await;
    assert_ne!(a.feed.state(), FeedState::Stopped);
}
