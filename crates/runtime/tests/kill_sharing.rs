//! Passing kills on between a map's members (spec #382 §4, ADR 0019), with
//! peers driven by hand, hostile ones among them. Whole installations
//! sharing kills are tested in `polarized-app`, and gated maps in `gate.rs`.

mod common;

use std::collections::BTreeSet;
use std::time::{Duration, SystemTime};

use common::{
    Dirs, FakePeer, Kind, Node, ScriptedFeed, eventually, name, timestamp, wait_for_peer,
};
use polarized_core::{Kill, KillmailId, SystemId};
use polarized_net::{KillNews, MAX_KILLS_FRAME, PeerMsg};
use polarized_runtime::{KillReader, MAX_KILLS, Member, MemoryNetwork};
use tokio::io::AsyncWriteExt;
use tokio::time::Instant;

const SECOND: Duration = Duration::from_secs(1);
const MINUTE: Duration = Duration::from_secs(60);
const HOUR: Duration = Duration::from_secs(3600);

/// Long enough for a peer to be sent all there is to send, and short enough
/// that a peer which says nothing meanwhile isn't given up on.
const A_WHILE: Duration = Duration::from_secs(40);

/// The time now, in whole seconds as kills are sent.
fn now() -> SystemTime {
    let since = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap();
    SystemTime::UNIX_EPOCH + Duration::from_secs(since.as_secs())
}

/// Kill `id`, this long ago.
fn kill(id: u64, ago: Duration) -> Kill {
    kill_at(id, now() - ago)
}

fn kill_at(id: u64, killed_at: SystemTime) -> Kill {
    Kill {
        id: KillmailId(id),
        system: SystemId(31_001_827),
        killed_at: timestamp(killed_at),
        ship_type: 587,
        npc_only: false,
        isk: Some(1_000_000),
    }
}

fn news(kills: &[Kill], number: Option<u64>) -> PeerMsg {
    PeerMsg::Kills(KillNews {
        kills: kills.to_vec(),
        number,
    })
}

/// The kills `member`'s map holds, by ID.
fn held(member: &Member) -> BTreeSet<u64> {
    member.kills().borrow().iter().map(|k| k.id.0).collect()
}

async fn holds(member: &Member, ids: impl IntoIterator<Item = u64>) {
    let ids: BTreeSet<u64> = ids.into_iter().collect();
    eventually("the kills", || async { held(member) == ids }).await;
}

async fn number_is(member: &Member, number: u64) {
    eventually(&format!("number {number}"), || async {
        member.kills().borrow().number() == Some(number)
    })
    .await;
}

/// One installation with a map, and a feed that it reads whatever the map's
/// peers send: it has another map, with no peers.
struct Reading {
    node: Node,
    map: Member,
    feed: ScriptedFeed,
    reader: KillReader,
}

impl Reading {
    async fn new(network: &MemoryNetwork, dirs: &Dirs) -> Self {
        let node = Node::open(network, dirs, "a").await;
        let map = node.installation.create_map(name("Chain")).await.unwrap();
        node.installation.create_map(name("Alone")).await.unwrap();
        let feed = ScriptedFeed::default();
        let reader = KillReader::new(feed.clone());
        Self {
            node,
            map,
            feed,
            reader,
        }
    }

    /// Reads `kills` from the feed, whose numbers start at 1.
    async fn read(&self, kills: &[Kill]) {
        for kill in kills {
            self.feed.publish(*kill, now());
        }
        let installation = &self.node.installation;
        self.feed.read_all(&self.reader, installation, now()).await;
    }
}

/// The kill messages that reach `peer` within `time`, and when.
async fn received(peer: &mut FakePeer, time: Duration) -> Vec<(Duration, KillNews)> {
    let start = Instant::now();
    let mut received = Vec::new();
    while let Ok(msg) = tokio::time::timeout_at(start + time, peer.reader.read()).await {
        if let PeerMsg::Kills(news) = msg.expect("the session lives on") {
            received.push((start.elapsed(), news));
        }
    }
    received
}

/// The next kill message to `peer`.
async fn next_kills(peer: &mut FakePeer) -> KillNews {
    loop {
        if let PeerMsg::Kills(news) = peer.reader.read().await.unwrap() {
            return news;
        }
    }
}

fn ids(news: &KillNews) -> Vec<u64> {
    news.kills.iter().map(|k| k.id.0).collect()
}

#[tokio::test(start_paused = true)]
async fn a_peer_gets_every_recent_kill_on_connecting_and_then_only_new_ones() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let a = Reading::new(&network, &dirs).await;
    let kills = [kill(1, HOUR), kill(2, MINUTE)];
    a.read(&kills).await;

    let mut peer = FakePeer::connect(&network, &a.map, "fake").await;
    let first = next_kills(&mut peer).await;
    assert_eq!(first.kills, [kills[1], kills[0]]);
    assert_eq!(first.number, Some(2));

    a.read(&[kill(3, SECOND)]).await;
    let then = received(&mut peer, A_WHILE).await;
    assert_eq!(then.len(), 1);
    assert_eq!((ids(&then[0].1), then[0].1.number), (vec![3], Some(3)));

    // The feed can have a kill again under another number.
    a.read(&[kill(3, SECOND)]).await;
    let again = next_kills(&mut peer).await;
    assert_eq!((ids(&again), again.number), (vec![], Some(4)));
}

#[tokio::test(start_paused = true)]
async fn what_a_peer_sent_goes_on_to_the_others_but_not_back_to_it() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let a = Reading::new(&network, &dirs).await;
    let mut from = FakePeer::connect(&network, &a.map, "from").await;
    let mut to = FakePeer::connect(&network, &a.map, "to").await;
    wait_for_peer(&a.map, &to.addr, Kind::Connected).await;

    let heard = kill(1, MINUTE);
    from.send_msg(&news(&[heard], Some(70))).await;

    let passed_on = next_kills(&mut to).await;
    assert_eq!(passed_on.kills, [heard]);
    assert_eq!(passed_on.number, Some(70));
    // One that connects later gets it too.
    let mut late = FakePeer::connect(&network, &a.map, "late").await;
    assert_eq!(next_kills(&mut late).await, passed_on);
    // A second copy is no news to anyone.
    to.send_msg(&news(&[heard], Some(70))).await;
    for peer in [&mut from, &mut to, &mut late] {
        assert_eq!(received(peer, A_WHILE).await, []);
    }
}

#[tokio::test(start_paused = true)]
async fn only_a_higher_number_is_passed_on_with_or_without_kills() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let a = Reading::new(&network, &dirs).await;
    let mut from = FakePeer::connect(&network, &a.map, "from").await;
    let mut to = FakePeer::connect(&network, &a.map, "to").await;
    wait_for_peer(&a.map, &to.addr, Kind::Connected).await;

    from.send_msg(&news(&[], Some(70))).await;
    assert_eq!(next_kills(&mut to).await.number, Some(70));

    // Kills with a lower number or none are still kills.
    from.send_msg(&news(&[kill(1, MINUTE)], Some(69))).await;
    let passed_on = next_kills(&mut to).await;
    assert_eq!((ids(&passed_on), passed_on.number), (vec![1], None));
    from.send_msg(&news(&[kill(2, MINUTE)], None)).await;
    let passed_on = next_kills(&mut to).await;
    assert_eq!((ids(&passed_on), passed_on.number), (vec![2], None));

    from.send_msg(&news(&[], Some(70))).await;
    from.send_msg(&news(&[], Some(3))).await;
    assert_eq!(received(&mut to, A_WHILE).await, []);
    let kills = a.map.kills();
    assert_eq!(kills.borrow().number(), Some(70));
    assert_eq!(kills.borrow().heard_number(), Some(70));
}

#[tokio::test(start_paused = true)]
async fn a_file_with_no_recent_kill_passes_only_its_number_on() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let a = Reading::new(&network, &dirs).await;
    let mut peer = FakePeer::connect(&network, &a.map, "fake").await;

    a.read(&[kill(1, 4 * HOUR)]).await;

    let sent = next_kills(&mut peer).await;
    assert_eq!((sent.kills, sent.number), (vec![], Some(1)));
}

#[tokio::test(start_paused = true)]
async fn a_number_read_here_and_one_heard_are_told_apart() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let a = Reading::new(&network, &dirs).await;
    let kills = a.map.kills();
    a.read(&[kill(1, MINUTE), kill(2, MINUTE)]).await;
    assert_eq!(kills.borrow().number(), Some(2));
    assert_eq!(kills.borrow().heard_number(), None);

    let mut peer = FakePeer::connect(&network, &a.map, "fake").await;
    peer.send_msg(&news(&[], Some(1))).await;
    eventually("the number", || async {
        kills.borrow().heard_number() == Some(1)
    })
    .await;
    assert_eq!(kills.borrow().number(), Some(2));

    peer.send_msg(&news(&[], Some(9))).await;
    number_is(&a.map, 9).await;
}

#[tokio::test(start_paused = true)]
async fn impossible_kills_are_dropped_and_not_passed_on() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let a = Reading::new(&network, &dirs).await;
    let mut from = FakePeer::connect(&network, &a.map, "from").await;
    let mut to = FakePeer::connect(&network, &a.map, "to").await;
    wait_for_peer(&a.map, &to.addr, Kind::Connected).await;

    // A minute off the limits on either side: the clock goes on meanwhile.
    let sent = [
        kill_at(1, now() + 6 * MINUTE),
        kill_at(2, now() + 4 * MINUTE),
        kill(3, 3 * HOUR - MINUTE),
        kill(4, 3 * HOUR + MINUTE),
        kill_at(5, SystemTime::UNIX_EPOCH),
    ];
    from.send_msg(&news(&sent, None)).await;

    holds(&a.map, [2, 3]).await;
    assert_eq!(ids(&next_kills(&mut to).await), [2, 3]);
    assert_eq!(received(&mut to, A_WHILE).await, []);
}

#[tokio::test(start_paused = true)]
async fn kills_with_numbers_the_ui_cant_tell_apart_are_dropped_and_not_passed_on() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let a = Reading::new(&network, &dirs).await;
    let mut from = FakePeer::connect(&network, &a.map, "from").await;
    let mut to = FakePeer::connect(&network, &a.map, "to").await;
    wait_for_peer(&a.map, &to.addr, Kind::Connected).await;

    // JavaScript reads both 2^53 and the next one as 2^53.
    let most = 9_007_199_254_740_991;
    let worth = |id, isk| Kill {
        isk: Some(isk),
        ..kill(id, MINUTE)
    };
    let sent = [
        kill(most, MINUTE),
        kill(most + 1, MINUTE),
        kill(most + 2, MINUTE),
        kill(u64::MAX, MINUTE),
        worth(1, most),
        worth(2, most + 1),
    ];
    from.send_msg(&news(&sent, Some(7))).await;

    holds(&a.map, [1, most]).await;
    let passed_on = next_kills(&mut to).await;
    assert_eq!(
        (ids(&passed_on), passed_on.number),
        (vec![most, 1], Some(7))
    );
}

#[tokio::test(start_paused = true)]
async fn what_was_read_here_beats_a_members_copy_and_the_first_copy_heard_stays() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let a = Reading::new(&network, &dirs).await;
    let mut peer = FakePeer::connect(&network, &a.map, "fake").await;
    let copy = |isk| Kill {
        isk: Some(isk),
        ..kill(1, MINUTE)
    };
    let first = copy(1);
    peer.send_msg(&news(&[first], Some(7))).await;
    peer.send_msg(&news(&[copy(2)], Some(8))).await;
    number_is(&a.map, 8).await;
    let held = |map: &Member| -> Vec<Kill> { map.kills().borrow().iter().copied().collect() };
    assert_eq!(held(&a.map), [first]);

    let read = copy(3);
    a.read(&[read]).await;
    assert_eq!(held(&a.map), [read]);
    peer.send_msg(&news(&[copy(4)], Some(9))).await;
    number_is(&a.map, 9).await;
    assert_eq!(held(&a.map), [read]);
}

#[tokio::test(start_paused = true)]
async fn what_is_heard_in_one_map_never_reaches_another() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let a = Reading::new(&network, &dirs).await;
    let installation = &a.node.installation;
    let other = installation.create_map(name("Other")).await.unwrap();
    let mut on_other = FakePeer::connect(&network, &other, "on-other").await;
    let mut peer = FakePeer::connect(&network, &a.map, "fake").await;

    let made_up = Kill {
        isk: Some(666),
        ..kill(2, MINUTE)
    };
    let heard = [kill(1, MINUTE), made_up];
    peer.send_msg(&news(&heard, Some(70))).await;
    number_is(&a.map, 70).await;
    // What is read afterwards goes to all, and only that.
    let read = kill(2, MINUTE);
    a.read(&[read]).await;
    let later = installation.create_map(name("Later")).await.unwrap();

    let mut on_later = FakePeer::connect(&network, &later, "on-later").await;
    for (map, peer) in [(&other, &mut on_other), (&later, &mut on_later)] {
        let kills = map.kills().borrow().clone();
        assert_eq!(kills.iter().collect::<Vec<_>>(), [&read]);
        assert_eq!((kills.number(), kills.heard_number()), (Some(1), None));
        let sent = received(peer, A_WHILE).await;
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0].1.kills, [read]);
        assert_eq!(sent[0].1.number, Some(1));
    }
    assert_eq!(held(&a.map), BTreeSet::from([1, 2]));
}

#[tokio::test(start_paused = true)]
async fn catching_a_peer_up_keeps_to_the_pace_and_the_number_goes_last() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let a = Reading::new(&network, &dirs).await;
    // 25 messages' worth: the most a map holds.
    let start = now();
    let kills: Vec<Kill> = (1..=MAX_KILLS as u64)
        .map(|id| kill_at(id, start - Duration::from_secs(id)))
        .collect();
    a.read(&kills).await;

    let mut peer = FakePeer::connect(&network, &a.map, "fake").await;
    let messages = received(&mut peer, A_WHILE).await;

    assert_eq!(messages.len(), 25);
    assert!(messages.iter().all(|(_, news)| news.kills.len() == 200));
    // The latest first.
    let sent: Vec<u64> = messages.iter().flat_map(|(_, news)| ids(news)).collect();
    assert_eq!(sent, (1..=5000).collect::<Vec<_>>());
    let numbers: Vec<_> = messages.iter().map(|(_, news)| news.number).collect();
    assert_eq!(numbers[..24], [None; 24]);
    assert_eq!(numbers[24], Some(5000));
    // 15 at once, then one every 2 seconds.
    let seconds: Vec<u64> = messages.iter().map(|(at, _)| at.as_secs()).collect();
    let mut expected = vec![0; 15];
    expected.extend((1..=10).map(|n| 2 * n));
    assert_eq!(seconds, expected);
}

#[tokio::test(start_paused = true)]
async fn new_kills_between_two_messages_go_together() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let a = Reading::new(&network, &dirs).await;
    let mut peer = FakePeer::connect(&network, &a.map, "fake").await;
    wait_for_peer(&a.map, &peer.addr, Kind::Connected).await;

    // 5 a second for a minute, as while catching up with the feed.
    let reading = async {
        for id in 1..=300 {
            a.read(&[kill(id, MINUTE)]).await;
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
    };
    let ((), messages) = tokio::join!(reading, received(&mut peer, 2 * MINUTE));

    let mut sent: Vec<u64> = messages.iter().flat_map(|(_, news)| ids(news)).collect();
    sent.sort_unstable();
    assert_eq!(sent, (1..=300).collect::<Vec<_>>(), "each once");
    assert!(messages.len() <= 15 + 31, "{}", messages.len());
    // Each number comes with or after the kills read up to it: here, the
    // kill of the same ID.
    let mut most = 0;
    for (_, news) in &messages {
        most = ids(news).into_iter().fold(most, u64::max);
        assert_eq!(news.number, Some(most));
    }
}

#[tokio::test(start_paused = true)]
async fn a_peers_messages_that_come_too_fast_are_dropped_whole() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let a = Reading::new(&network, &dirs).await;
    let mut peer = FakePeer::connect(&network, &a.map, "fake").await;
    wait_for_peer(&a.map, &peer.addr, Kind::Connected).await;

    for id in 1..=30 {
        let msg = news(&[kill(id, MINUTE)], Some(100 + id));
        peer.send_msg(&msg).await;
    }
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(held(&a.map), (1..=25).collect());
    assert_eq!(a.map.kills().borrow().number(), Some(125));

    // One more fits after a second, and then not another.
    tokio::time::sleep(SECOND).await;
    for id in [31, 32] {
        peer.send_msg(&news(&[kill(id, MINUTE)], None)).await;
    }
    holds(&a.map, (1..=25).chain([31])).await;
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert!(!held(&a.map).contains(&32));
}

#[tokio::test(start_paused = true)]
async fn after_dropped_kills_a_peers_numbers_count_only_once_the_feed_was_read_to_its_end() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let a = Reading::new(&network, &dirs).await;
    let mut from = FakePeer::connect(&network, &a.map, "from").await;
    let mut to = FakePeer::connect(&network, &a.map, "to").await;
    wait_for_peer(&a.map, &to.addr, Kind::Connected).await;
    let kills: Vec<Kill> = (1..=41).map(|id| kill(id, MINUTE)).collect();
    for kill in &kills {
        a.feed.publish(*kill, now());
    }

    // A connection that stalled brings many at once, and drops the last 15.
    for kill in &kills[..40] {
        from.send_msg(&news(&[*kill], Some(kill.id.0))).await;
    }
    holds(&a.map, 1..=25).await;
    tokio::time::sleep(10 * SECOND).await;
    from.send_msg(&news(&[kills[40]], Some(41))).await;

    holds(&a.map, (1..=25).chain([41])).await;
    assert_eq!(a.map.kills().borrow().number(), Some(25));
    let passed_on = received(&mut to, A_WHILE).await;
    let most = passed_on.iter().filter_map(|(_, news)| news.number).max();
    assert_eq!(most, Some(25));

    // It has them all once it has read the feed itself.
    let installation = &a.node.installation;
    a.feed.read_all(&a.reader, installation, now()).await;
    a.reader.step(installation, now()).await;
    holds(&a.map, 1..=41).await;
    let passed_on = received(&mut to, A_WHILE).await;
    let most = passed_on.iter().filter_map(|(_, news)| news.number).max();
    assert_eq!(most, Some(41));
    from.send_msg(&news(&[], Some(42))).await;
    number_is(&a.map, 42).await;
}

#[tokio::test(start_paused = true)]
async fn dropping_what_is_held_or_no_loss_leaves_a_peers_numbers_as_they_are() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let a = Reading::new(&network, &dirs).await;
    let mut peer = FakePeer::connect(&network, &a.map, "fake").await;
    wait_for_peer(&a.map, &peer.addr, Kind::Connected).await;

    let old = kill(2, 3 * HOUR + MINUTE);
    for number in 1..=40 {
        // The same one again and again, and one that has just got too old.
        peer.send_msg(&news(&[kill(1, SECOND), old], Some(number)))
            .await;
    }
    tokio::time::sleep(10 * SECOND).await;
    peer.send_msg(&news(&[], Some(41))).await;

    number_is(&a.map, 41).await;
    assert_eq!(held(&a.map), BTreeSet::from([1]));
}

#[tokio::test(start_paused = true)]
async fn a_kill_just_past_the_limit_ahead_costs_the_peer_that_passed_it_on_nothing() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let a = Reading::new(&network, &dirs).await;
    let mut peer = FakePeer::connect(&network, &a.map, "fake").await;
    // Made up by someone else, and let through by a clock that is ahead of
    // this one by less than a minute.
    let ahead = kill_at(1, now() + 5 * MINUTE + 30 * SECOND);
    peer.send_msg(&news(&[ahead], Some(1))).await;
    number_is(&a.map, 1).await;
    assert_eq!(held(&a.map), BTreeSet::new());

    // Further ahead, it is this clock that must be behind.
    let ahead = kill_at(2, now() + 7 * MINUTE);
    peer.send_msg(&news(&[ahead], Some(2))).await;
    peer.send_msg(&news(&[kill(3, MINUTE)], Some(3))).await;
    holds(&a.map, [3]).await;
    assert_eq!(a.map.kills().borrow().number(), Some(1));
}

#[tokio::test(start_paused = true)]
async fn an_oversized_kill_message_closes_the_session() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let a = Reading::new(&network, &dirs).await;
    let mut peer = FakePeer::connect(&network, &a.map, "fake").await;
    wait_for_peer(&a.map, &peer.addr, Kind::Connected).await;
    peer.send_msg(&news(&[kill(1, MINUTE)], None)).await;
    holds(&a.map, [1]).await;

    let mut frame = (MAX_KILLS_FRAME as u32 + 1).to_be_bytes().to_vec();
    frame.push(6); // The kill message's type
    peer.writer.write_all(&frame).await.unwrap();

    wait_for_peer(&a.map, &peer.addr, Kind::Unreachable).await;
    // The kills it sent before stay.
    assert_eq!(held(&a.map), BTreeSet::from([1]));
}

#[tokio::test(start_paused = true)]
async fn a_map_holds_the_5000_newest_of_what_peers_send_and_never_passes_a_dropped_one_on_again() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let a = Reading::new(&network, &dirs).await;
    let mut from = FakePeer::connect(&network, &a.map, "from").await;
    wait_for_peer(&a.map, &from.addr, Kind::Connected).await;
    let start = now();
    let aged = |id: u64| kill_at(id, start - Duration::from_secs(id));
    // Kill 5001 is the oldest, and comes first.
    let sent: Vec<Kill> = (1..=MAX_KILLS as u64 + 1).rev().map(aged).collect();
    for kills in sent.chunks(200) {
        from.send_msg(&news(kills, None)).await;
        tokio::time::sleep(SECOND).await;
    }
    holds(&a.map, 1..=5000).await;

    // Someone who still has it sends it again.
    let mut to = FakePeer::connect(&network, &a.map, "to").await;
    let caught_up = received(&mut to, A_WHILE).await;
    let sent: usize = caught_up.iter().map(|(_, news)| news.kills.len()).sum();
    assert_eq!(sent, 5000);
    from.send_msg(&news(&[aged(5001)], Some(7))).await;
    number_is(&a.map, 7).await;

    assert_eq!(held(&a.map), (1..=5000).collect());
    let passed_on = received(&mut to, A_WHILE).await;
    assert_eq!(passed_on.len(), 1);
    assert_eq!(passed_on[0].1.kills, []);
}

#[tokio::test(start_paused = true)]
async fn a_kill_read_with_a_wrong_clock_here_still_reaches_the_peers() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let a = Reading::new(&network, &dirs).await;
    let mut peer = FakePeer::connect(&network, &a.map, "fake").await;
    wait_for_peer(&a.map, &peer.addr, Kind::Connected).await;
    // The burst is used up, so what comes next has to wait.
    for id in 1..=15 {
        a.read(&[kill(id, MINUTE)]).await;
        next_kills(&mut peer).await;
    }

    a.read(&[kill(16, MINUTE)]).await;
    tokio::time::sleep(Duration::from_millis(100)).await;
    // The clock here is a day ahead: the map drops them all at once.
    a.node.installation.age_out_kills(now() + 24 * HOUR);
    assert_eq!(held(&a.map), BTreeSet::new());

    assert_eq!(ids(&next_kills(&mut peer).await), [16]);
}

#[tokio::test(start_paused = true)]
async fn the_map_goes_ahead_of_the_kills() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let a = Reading::new(&network, &dirs).await;
    let start = now();
    let kills: Vec<Kill> = (1..=3000)
        .map(|id| kill_at(id, start - Duration::from_secs(id)))
        .collect();
    a.read(&kills).await;

    let mut peer = FakePeer::connect(&network, &a.map, "fake").await;
    let mut kinds = Vec::new();
    while kinds.len() < 3 {
        kinds.push(match peer.reader.read().await.unwrap() {
            PeerMsg::Presence(_) => "presence",
            PeerMsg::Sync(_) => "sync",
            PeerMsg::Kills(_) => "kills",
            other => panic!("{other:?}"),
        });
    }
    assert_eq!(kinds, ["presence", "sync", "kills"]);
}
