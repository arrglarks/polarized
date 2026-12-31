//! What a session puts up with from its peer (#471): one that sends too
//! fast is slowed down, and one that falls silent is given up on. And how a
//! member keeps from sending too fast itself (#472).

use std::time::Duration;

use crate::common::*;
use polarized_core::{
    ActorId, DocumentId, GateGraph, HoleSpawns, HoleType, HoleTypeInfo, HoleTypes, MapDocument,
    MapId, PeerSyncState, SpawnClass, System, SystemClasses, SystemId, TargetClass, Timestamp,
};
use polarized_net::PeerMsg;
use polarized_runtime::{
    CharacterPresence, Member, MemoryNetwork, PeerState, PeerStatus, REDIAL_INTERVAL, Reported,
    Status,
};
use tokio::io::AsyncWriteExt;
use tokio::task::JoinSet;
use tokio::time::Instant;

/// A hand-driven peer's own copy of the map, to make sync messages with.
struct MapCopy {
    doc: MapDocument,
    sync: PeerSyncState,
}

impl MapCopy {
    /// Syncs `peer` with `member` until it holds the whole map.
    async fn sync(peer: &mut FakePeer, member: &Member) -> Self {
        let id = DocumentId {
            map_id: member.map_id(),
            epoch: member.epoch().unwrap(),
        };
        let mut copy = Self::empty(id);
        while !copy.is_in_sync() {
            copy.answer(peer).await;
            copy.receive(peer).await;
        }
        copy
    }

    /// A copy that holds nothing yet.
    fn empty(id: DocumentId) -> Self {
        Self {
            doc: MapDocument::empty(id, Self::actor()),
            sync: PeerSyncState::new(),
        }
    }

    fn actor() -> ActorId {
        ActorId(vec![7; 16])
    }

    /// Whether it holds the member's whole map, as far as it has heard.
    fn is_in_sync(&mut self) -> bool {
        self.doc.is_initialised() && self.doc.is_in_sync(&self.sync)
    }

    /// Sends the next sync message from `peer`, if there is one to send.
    async fn answer(&mut self, peer: &mut FakePeer) {
        if let Some(bytes) = self.doc.generate_sync_message(&mut self.sync) {
            peer.send_msg(&PeerMsg::Sync(bytes)).await;
        }
    }

    /// Takes in every sync message that reaches `peer` within `time`, without
    /// answering. Returns how many there were.
    async fn receive_for(&mut self, peer: &mut FakePeer, time: Duration) -> usize {
        let until = Instant::now() + time;
        let mut messages = 0;
        while let Ok(msg) = tokio::time::timeout_at(until, peer.reader.read()).await {
            messages += usize::from(self.take_in(msg.unwrap()));
        }
        messages
    }

    fn systems(&self) -> Vec<u32> {
        let state = self.doc.state().unwrap();
        state.systems.keys().map(|s| s.0).collect()
    }

    /// Takes in the next message to `peer`, if it is a sync message.
    async fn receive(&mut self, peer: &mut FakePeer) {
        self.take_in(peer.reader.read().await.unwrap());
    }

    /// Takes in `msg` if it is a sync message, and returns whether it is.
    fn take_in(&mut self, msg: PeerMsg) -> bool {
        let PeerMsg::Sync(bytes) = msg else {
            return false;
        };
        self.doc
            .receive_sync_message(&mut self.sync, &bytes)
            .unwrap();
        true
    }

    /// Adds system `id`, and returns the sync message that brings it.
    ///
    /// Automerge guesses which changes the other side lacks, and wrongly
    /// leaves one out about 1% of the time. Real members then ask for it and
    /// get it, but most peers here don't answer, so it and all that builds
    /// on it would never arrive (#484). This makes another change instead,
    /// until one is in its message.
    fn add_system(&mut self, id: u32) -> PeerMsg {
        let before = self.doc.save();
        let load = || MapDocument::load(self.doc.id(), Self::actor(), &before).unwrap();
        for added_at in 1.. {
            let (mut doc, mut sync) = (load(), self.sync.clone());
            let system = System::new(SystemId(id), Timestamp(added_at));
            doc.put_system(&system).unwrap();
            let bytes = doc
                .generate_sync_message(&mut sync)
                .expect("a message for each change");
            // What a member that lacks only this change makes of it.
            let mut member = load();
            member
                .receive_sync_message(&mut PeerSyncState::new(), &bytes)
                .unwrap();
            if member.heads() == doc.heads() {
                (self.doc, self.sync) = (doc, sync);
                return PeerMsg::Sync(bytes);
            }
        }
        unreachable!("one of them is in its message")
    }
}

/// The inputs are fixed, so it does the same on every run. A plain sync
/// message lacks its change for a few of these members (#484).
#[test]
fn a_map_copys_message_always_brings_its_change() {
    let lost = (0..1000u32).filter(|n| {
        let actor = ActorId(n.to_be_bytes().to_vec());
        let mut member = MapDocument::create(MapId([0; 16]), name("Chain"), actor);
        let system = System::new(SystemId(31000001), Timestamp(1));
        member.put_system(&system).unwrap();
        let mut member_sync = PeerSyncState::new();
        let mut copy = MapCopy::empty(member.id());
        while !copy.is_in_sync() {
            if let Some(bytes) = copy.doc.generate_sync_message(&mut copy.sync) {
                member
                    .receive_sync_message(&mut member_sync, &bytes)
                    .unwrap();
            }
            if let Some(bytes) = member.generate_sync_message(&mut member_sync) {
                copy.take_in(PeerMsg::Sync(bytes));
            }
        }
        let PeerMsg::Sync(bytes) = copy.add_system(31000100) else {
            unreachable!("it is a sync message");
        };
        member
            .receive_sync_message(&mut member_sync, &bytes)
            .unwrap();
        member.state().unwrap() != copy.doc.state().unwrap()
    });
    assert_eq!(lost.count(), 0);
}

/// A member with one map, holding system 31000001, and no peers yet.
async fn lone_member(network: &MemoryNetwork, dirs: &Dirs) -> (Node, Member) {
    let a = Node::open(network, dirs, "a").await;
    let map = a.installation.create_map(name("Chain")).await.unwrap();
    add_system(&map, 31000001).await;
    (a, map)
}

#[tokio::test(start_paused = true)]
async fn an_edit_does_not_wait_behind_a_flood_of_a_peers_sync_messages() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a) = lone_member(&network, &dirs).await;
    let mut peer = FakePeer::connect(&network, &map_a, "fake").await;
    let mut copy = MapCopy::sync(&mut peer, &map_a).await;
    let mut status = map_a.status();

    for i in 0..60 {
        let msg = copy.add_system(31000100 + i);
        peer.send_msg(&msg).await;
    }
    let is_change = |s: &Status| matches!(s, Status::Changed { .. });
    next_matching(&mut status, "the flood to arrive", is_change).await;

    let more = std::iter::from_fn(|| status.try_recv().ok()).filter(is_change);
    let handled = 1 + more.count();
    // The systems are read right behind the edit, in the same queue. (By the
    // time this test runs again, more of the flood may have been handled.)
    let ((), by_then) = tokio::join!(add_system(&map_a, 31000002), systems(&map_a));
    // Not counting the map's first system and the edit's own.
    let ahead = by_then.len() - 2 - handled;
    assert!(ahead <= 1, "{ahead} of the peer's changes went ahead of it");

    peer.send_msg(&copy.add_system(31000200)).await;
    eventually("the whole flood to arrive", || async {
        systems(&map_a).await.len() == 63
    })
    .await;
    a.installation.shutdown().await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn a_burst_over_the_cap_is_delayed_and_both_members_still_get_the_same_map() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a) = lone_member(&network, &dirs).await;
    let mut peer = FakePeer::connect(&network, &map_a, "fake").await;
    let mut copy = MapCopy::sync(&mut peer, &map_a).await;
    // Whatever syncing took of the burst is back by then.
    tokio::time::sleep(Duration::from_secs(10)).await;

    let started = Instant::now();
    for i in 0..200 {
        let msg = copy.add_system(31000100 + i);
        peer.send_msg(&msg).await;
    }
    // A burst of 100, and 20 a second from then on.
    tokio::time::sleep_until(started + Duration::from_millis(2_500)).await;
    let taken = systems(&map_a).await.len() - 1;
    assert!((145..=155).contains(&taken), "{taken} after 2.5 s");
    tokio::time::sleep_until(started + Duration::from_millis(4_500)).await;
    assert!(systems(&map_a).await.len() < 201);
    tokio::time::sleep_until(started + Duration::from_millis(5_500)).await;
    assert_eq!(systems(&map_a).await.len(), 201, "none were dropped");
    assert!(peer_is(&map_a, &peer.addr, Kind::Connected));

    // A's own changes still reach the peer.
    add_system(&map_a, 31000002).await;
    while !copy
        .doc
        .state()
        .unwrap()
        .systems
        .contains_key(&SystemId(31000002))
    {
        copy.receive(&mut peer).await;
        // A's message may lack the change, until the peer asks for it.
        copy.answer(&mut peer).await;
    }
    assert_eq!(copy.doc.state().unwrap(), map_a.state().await.unwrap());
    a.installation.shutdown().await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn what_a_slowed_down_peer_sent_before_it_hung_up_still_arrives() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a) = lone_member(&network, &dirs).await;
    let mut peer = FakePeer::connect(&network, &map_a, "fake").await;
    let mut copy = MapCopy::sync(&mut peer, &map_a).await;

    // More than the burst and 5 s at the cap.
    for i in 0..300 {
        peer.send_msg(&copy.add_system(31000100 + i)).await;
    }
    let addr = peer.addr.clone();
    drop(peer);
    wait_for_peer(&map_a, &addr, Kind::Unreachable).await;
    assert_eq!(systems(&map_a).await.len(), 301);
    a.installation.shutdown().await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn a_session_with_a_silent_peer_closes_after_150_seconds_and_the_peer_is_redialed() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a) = lone_member(&network, &dirs).await;
    let mut peer = FakePeer::connect(&network, &map_a, "fake").await;
    peer.send_presence(Vec::new()).await;
    wait_for_peer(&map_a, &peer.addr, Kind::Connected).await;
    let heard = Instant::now();

    tokio::time::sleep_until(heard + Duration::from_secs(149)).await;
    assert!(peer_is(&map_a, &peer.addr, Kind::Connected));
    assert_eq!(a.transport.dials(), 0);
    tokio::time::sleep_until(heard + Duration::from_secs(151)).await;
    assert!(peer_is(&map_a, &peer.addr, Kind::Unreachable));
    // Heartbeats, but no goodbye.
    let mut snapshots = 0;
    while peer.next_presence().await.is_some() {
        snapshots += 1;
    }
    assert_eq!(snapshots, 3, "on connecting, at 60 s and at 120 s");

    tokio::time::sleep_until(heard + Duration::from_secs(151) + REDIAL_INTERVAL).await;
    assert_eq!(a.transport.dials(), 1);
    a.installation.shutdown().await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn heartbeats_alone_keep_a_session_open_without_any_characters() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, b, map_b) = shared_map(&network, &dirs).await;
    wait_for_peer(&map_a, &address(&map_b).await, Kind::Connected).await;
    wait_for_peer(&map_b, &address(&map_a).await, Kind::Connected).await;
    let dials = b.transport.dials();
    let (mut status_a, mut status_b) = (map_a.status(), map_b.status());

    tokio::time::sleep(Duration::from_secs(3600)).await;
    for status in [&mut status_a, &mut status_b] {
        while let Ok(event) = status.try_recv() {
            assert!(!matches!(event, Status::Peer { .. }), "{event:?}");
        }
    }
    assert_eq!((a.transport.dials(), b.transport.dials()), (0, dials));
    a.installation.shutdown().await.unwrap();
    b.installation.shutdown().await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn a_sync_message_that_takes_minutes_to_arrive_keeps_the_session_open() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a) = lone_member(&network, &dirs).await;
    let mut peer = FakePeer::connect(&network, &map_a, "fake").await;
    let mut copy = MapCopy::sync(&mut peer, &map_a).await;

    // A few bytes every 100 s, and no heartbeats in between.
    let mut frame = Vec::new();
    let msg = copy.add_system(31000100);
    polarized_net::write_msg(&mut frame, &msg).await.unwrap();
    for piece in frame.chunks(frame.len().div_ceil(5)) {
        tokio::time::sleep(Duration::from_secs(100)).await;
        assert!(peer_is(&map_a, &peer.addr, Kind::Connected));
        assert_eq!(systems(&map_a).await, [31000001]);
        peer.writer.write_all(piece).await.unwrap();
    }
    eventually("the message to arrive", || async {
        systems(&map_a).await == [31000001, 31000100]
    })
    .await;
    assert!(peer_is(&map_a, &peer.addr, Kind::Connected));
    a.installation.shutdown().await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn slowing_a_peer_down_does_not_count_as_its_silence() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a) = lone_member(&network, &dirs).await;
    let mut peer = FakePeer::connect(&network, &map_a, "fake").await;
    wait_for_peer(&map_a, &peer.addr, Kind::Connected).await;

    // Sent all at once, and then nothing more. A's last bytes from the peer
    // come well before it has taken all of these.
    let sent = Instant::now();
    for _ in 0..4_100 {
        peer.send_presence(Vec::new()).await;
    }
    // A burst of 100, then 4000 at 20 a second.
    let taken = sent + Duration::from_secs(200);
    tokio::time::sleep_until(taken + Duration::from_secs(148)).await;
    assert!(peer_is(&map_a, &peer.addr, Kind::Connected));
    tokio::time::sleep_until(taken + Duration::from_secs(152)).await;
    assert!(peer_is(&map_a, &peer.addr, Kind::Unreachable));
    a.installation.shutdown().await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn a_peer_turned_away_as_a_duplicate_gets_a_session_once_the_old_one_times_out() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, b, map_b) = shared_map(&network, &dirs).await;
    let (addr_a, addr_b) = (address(&map_a).await, address(&map_b).await);
    // The member with the smaller address keeps the session it dialed
    // (ADR 0006).
    let ((near, near_map, near_addr), (far, far_map, far_addr)) = if addr_a < addr_b {
        ((a, map_a, addr_a), (b, map_b, addr_b))
    } else {
        ((b, map_b, addr_b), (a, map_a, addr_a))
    };
    far.transport.set_blocked(true);
    for node in [&near, &far] {
        node.transport.cut();
    }
    wait_for_peer(&near_map, &far_addr, Kind::Unreachable).await;
    wait_for_peer(&near_map, &far_addr, Kind::Connected).await;
    wait_for_peer(&far_map, &near_addr, Kind::Connected).await;
    let mut status = near_map.status();

    // The connection dies, which only the far member notices.
    let died = Instant::now();
    near.transport.set_blocked(true);
    near.transport.stall_reads();
    near.transport.stall_writes();
    near.transport.cut();
    wait_for_peer(&far_map, &near_addr, Kind::Unreachable).await;
    far.transport.set_blocked(false);
    let dials = far.transport.dials();

    // It dials again, and is turned away.
    tokio::time::sleep_until(died + Duration::from_secs(145)).await;
    assert_eq!(far.transport.dials(), dials + 2);
    assert!(peer_is(&far_map, &near_addr, Kind::Unreachable));
    while let Ok(event) = status.try_recv() {
        assert!(!matches!(event, Status::Peer { .. }), "{event:?}");
    }

    wait_for_peer(&near_map, &far_addr, Kind::Unreachable).await;
    assert!(died.elapsed() < Duration::from_secs(152));
    wait_for_peer(&near_map, &far_addr, Kind::Connected).await;
    assert!(died.elapsed() < Duration::from_secs(152) + REDIAL_INTERVAL);
    add_system(&far_map, 31000002).await;
    converge(&[&near_map, &far_map]).await;
    near.installation.shutdown().await.unwrap();
    far.installation.shutdown().await.unwrap();
}

/// Long enough for a message to arrive on a connection without latency.
const PROMPTLY: Duration = Duration::from_millis(50);

#[tokio::test(start_paused = true)]
async fn on_a_quiet_map_each_change_goes_at_once_even_to_a_peer_that_does_not_answer() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a) = lone_member(&network, &dirs).await;
    let mut peer = FakePeer::connect(&network, &map_a, "fake").await;
    let mut copy = MapCopy::sync(&mut peer, &map_a).await;

    for id in 31000002..31000022 {
        copy.receive_for(&mut peer, Duration::from_secs(1)).await;
        add_system(&map_a, id).await;
        assert_eq!(copy.receive_for(&mut peer, PROMPTLY).await, 1);
        assert_eq!(copy.systems(), systems(&map_a).await);
    }
    a.installation.shutdown().await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn changes_in_quick_succession_go_together_even_to_a_peer_that_does_not_answer() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a) = lone_member(&network, &dirs).await;
    let mut peer = FakePeer::connect(&network, &map_a, "fake").await;
    let mut copy = MapCopy::sync(&mut peer, &map_a).await;
    // Whatever syncing took of the burst is back by then.
    copy.receive_for(&mut peer, Duration::from_secs(10)).await;

    for id in 31000002..31000052 {
        add_system(&map_a, id).await;
    }
    // A burst of 5, and the rest in one message 200 ms later.
    assert_eq!(copy.receive_for(&mut peer, PROMPTLY).await, 5);
    assert_eq!(copy.systems().len(), 6);
    let later = Duration::from_millis(200);
    assert_eq!(copy.receive_for(&mut peer, later).await, 1);
    assert_eq!(copy.systems(), systems(&map_a).await);
    let quiet = Duration::from_secs(10);
    assert_eq!(copy.receive_for(&mut peer, quiet).await, 0);
    a.installation.shutdown().await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn a_peer_still_hears_that_its_change_arrived_when_the_answer_was_held_back() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a) = lone_member(&network, &dirs).await;
    let mut peer = FakePeer::connect(&network, &map_a, "fake").await;
    let mut copy = MapCopy::sync(&mut peer, &map_a).await;
    copy.receive_for(&mut peer, Duration::from_secs(10)).await;

    // A has sent its burst when the peer's change arrives, so its answer
    // waits.
    for id in 31000002..=31000006 {
        add_system(&map_a, id).await;
    }
    peer.send_msg(&copy.add_system(31000100)).await;
    eventually("the peer's change to arrive", || async {
        systems(&map_a).await.len() == 7
    })
    .await;
    // Meanwhile the peer answers the burst: now both have the same map.
    assert_eq!(copy.receive_for(&mut peer, PROMPTLY).await, 5);
    assert!(!copy.doc.is_in_sync(&copy.sync));
    let answer = copy.doc.generate_sync_message(&mut copy.sync);
    peer.send_msg(&PeerMsg::Sync(answer.unwrap())).await;

    assert_eq!(copy.receive_for(&mut peer, Duration::from_secs(1)).await, 1);
    assert!(copy.doc.is_in_sync(&copy.sync));
    a.installation.shutdown().await.unwrap();
}

/// No stargates, no known classes and no known hole types: every jump is
/// through a wormhole.
struct NoGates;

impl GateGraph for NoGates {
    fn gate_neighbours(&self, _: SystemId) -> impl Iterator<Item = SystemId> {
        std::iter::empty()
    }
}

impl SystemClasses for NoGates {
    fn class_of(&self, _: SystemId) -> Option<TargetClass> {
        None
    }
}

impl HoleSpawns for NoGates {
    fn hole_type_codes(&self) -> Vec<HoleType> {
        Vec::new()
    }

    fn spawn_classes(&self, _: &HoleType) -> Option<Vec<SpawnClass>> {
        None
    }

    fn statics_of(&self, _: SystemId) -> Vec<HoleType> {
        Vec::new()
    }
}

impl HoleTypes for NoGates {
    fn lookup(&self, _: &HoleType) -> Option<HoleTypeInfo> {
        None
    }

    fn longest_lifetime(&self) -> Duration {
        Duration::from_secs(48 * 3600)
    }
}

/// How far ahead of 20 messages a second `sent` ever got: over 100, and the
/// session that takes them delays reading.
fn most_ahead(sent: &[Instant]) -> f64 {
    let mut ahead = 0.0_f64;
    let mut most = 0.0_f64;
    let mut last = sent[0];
    for &at in sent {
        ahead = (ahead - 20.0 * (at - last).as_secs_f64()).max(0.0) + 1.0;
        most = most.max(ahead);
        last = at;
    }
    most
}

/// 20 characters, spread over 4 members all connected to each other with
/// `latency` each way, each jumping into a new system every 5 s for half a
/// minute. Returns the furthest that the messages in any direction of any
/// connection got ahead of the cap, and how long after the last change all
/// members had the same map.
async fn busy_map(latency: Duration) -> (f64, Duration) {
    const MEMBERS: usize = 4;
    const JUMPS: u32 = 6;
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let mut nodes = Vec::new();
    let mut maps: Vec<Member> = Vec::new();
    for i in 0..MEMBERS {
        let node = Node::open(&network, &dirs, &format!("node{i}")).await;
        node.transport.set_latency(latency);
        let map = match maps.last() {
            None => {
                let map = node.installation.create_map(name("Chain")).await.unwrap();
                add_system(&map, 31000001).await;
                map
            }
            // It lists the last one and everyone that one knows.
            Some(last) => {
                let invite = last.invite().await.unwrap();
                node.installation.join(invite).await.unwrap()
            }
        };
        nodes.push(node);
        maps.push(map);
        converge(&maps.iter().collect::<Vec<_>>()).await;
        eventually("everyone to be connected", || async {
            maps.iter().all(|map| {
                let peers = map.peers();
                let connected = |p: &&PeerStatus| p.state == PeerState::Connected;
                peers.values().filter(connected).count() == i
            })
        })
        .await;
    }

    let started = Instant::now();
    let mut jumping = JoinSet::new();
    for character in 0..20 {
        let map = maps[character as usize % MEMBERS].clone();
        jumping.spawn(async move {
            let first = started + Duration::from_millis(250) * character;
            let mut from = SystemId(31000001);
            for jump in 0..JUMPS {
                tokio::time::sleep_until(first + Duration::from_secs(5) * jump).await;
                let to = SystemId(31000100 + character * 100 + jump);
                let mapped = map.record_jump(from, to, Timestamp(7), &NoGates).await;
                assert!(mapped.unwrap().is_some());
                map.set_presence(vec![CharacterPresence {
                    character_id: character.into(),
                    name: format!("Pilot {character}"),
                    online: true,
                    system: Reported::Known(to),
                    ship: Reported::Unknown,
                }]);
                from = to;
            }
        });
    }
    while let Some(done) = jumping.join_next().await {
        done.unwrap();
    }
    let last_change = Instant::now();
    converge(&maps.iter().collect::<Vec<_>>()).await;
    let settled = last_change.elapsed();
    assert_eq!(systems(&maps[0]).await.len(), 1 + 20 * JUMPS as usize);

    let sent = nodes.iter().flat_map(|node| node.transport.frames());
    let ahead = sent.map(|sent| most_ahead(&sent)).fold(0.0, f64::max);
    for node in nodes {
        node.installation.shutdown().await.unwrap();
    }
    (ahead, settled)
}

/// Without a limit on the sync messages sent, it goes over from about 300 ms
/// each way: a member answers each one while the two maps differ, so on a map
/// that never settles, ever more of them go back and forth (#472).
#[tokio::test(start_paused = true)]
async fn a_busy_map_stays_under_the_cap() {
    // Side by side, each on its own network, as one takes a while.
    let run = |ms| {
        let latency = Duration::from_millis(ms);
        async move { (latency, busy_map(latency).await) }
    };
    let runs = tokio::join!(run(150), run(500));
    for (latency, (ahead, settled)) in [runs.0, runs.1] {
        assert!(ahead < 100.0, "{ahead} messages ahead at {latency:?}");
        let round_trips = settled.as_secs_f64() / (2 * latency).as_secs_f64();
        assert!(
            round_trips < 3.0,
            "{round_trips} round trips at {latency:?}"
        );
    }
}
