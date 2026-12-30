//! The online list (ADR 0022): members pass on who is online, and with it
//! find each other, however few addresses their invites had.

use std::path::{Path, PathBuf};
use std::time::{Duration, UNIX_EPOCH};

use crate::common::*;
use polarized_core::SystemId;
use polarized_net::{OnlineEntry, PeerMsg, Presence};
use polarized_runtime::{
    CharacterPresence, HEARD_OF_DIAL_BURST, HEARD_OF_DIAL_INTERVAL, HEARD_OF_DIALS, Installation,
    Invite, MAX_FROM_ONE_PEER, MAX_SESSIONS, Member, MemoryNetwork, OnionAddr,
    PRESENCE_EXPIRES_AFTER, PRESENCE_STALE_AFTER, PeerState, REDIAL_INTERVAL, Reported,
    SURPLUS_GRACE, TARGET_SESSIONS,
};
use polarized_store::{DataDir, MapRecord, SeenOnline};
use tokio::time::Instant;

fn pilot(id: u64) -> CharacterPresence {
    CharacterPresence {
        character_id: id,
        name: format!("Pilot {id}"),
        online: true,
        system: Reported::Known(SystemId(31000001)),
        ship: Reported::Unknown,
    }
}

/// Long enough for three redials in a row (after 1, 2 and 4 minutes).
const REDIALS: Duration = Duration::from_secs(8 * 60);

/// The characters `member` sees, and whether each is stale.
fn shown(member: &Member) -> Vec<(u64, bool)> {
    let presence = member.presence();
    let presence = presence.borrow();
    let shown = presence.iter().map(|c| (c.character.character_id, c.stale));
    shown.collect()
}

async fn wait_until_shown(member: &Member, characters: &[(u64, bool)]) {
    eventually(&format!("{characters:?} to be shown"), || async {
        shown(member) == characters
    })
    .await;
}

/// How many peers `member` has a session with.
fn sessions(member: &Member) -> usize {
    let peers = member.peers();
    let connected = peers.values().filter(|p| p.state == PeerState::Connected);
    connected.count()
}

/// An invite to `member`'s map that lists only `member`.
async fn invite_to(member: &Member) -> Invite {
    let invite = member.invite().await.unwrap();
    let only = vec![invite.addresses()[0].clone()];
    Invite::new(
        invite.map_id(),
        invite.secret().clone(),
        name("Chain"),
        only,
    )
    .unwrap()
}

/// A map with these members, `m0` and on. All but the first joined from an
/// invite that lists only that one.
struct Map {
    nodes: Vec<Node>,
    members: Vec<Member>,
}

impl Map {
    async fn new(network: &MemoryNetwork, dirs: &Dirs, size: usize) -> Self {
        let first = Node::open(network, dirs, "m0").await;
        let map = first.installation.create_map(name("Chain")).await.unwrap();
        add_system(&map, 31000001).await;
        let mut this = Self {
            nodes: vec![first],
            members: vec![map],
        };
        for i in 1..size {
            let node = Node::open(network, dirs, &format!("m{i}")).await;
            let invite = invite_to(&this.members[0]).await;
            this.members
                .push(node.installation.join(invite).await.unwrap());
            this.nodes.push(node);
        }
        this
    }

    async fn addresses(&self) -> Vec<OnionAddr> {
        let mut addresses = Vec::new();
        for member in &self.members {
            addresses.push(member.wait_for_onion_service().await.unwrap());
        }
        addresses
    }

    async fn converge(&self) {
        converge(&self.members.iter().collect::<Vec<_>>()).await;
    }

    /// Waits until each has a session with every other. That can take a few
    /// redials.
    async fn all_connected(&self) {
        let others = self.members.len() - 1;
        eventually_within(REDIALS, "everyone to connect to everyone", || async {
            self.members.iter().all(|m| sessions(m) == others)
        })
        .await;
    }

    async fn shutdown(self) {
        for node in self.nodes {
            node.installation.shutdown().await.unwrap();
        }
    }
}

/// Changes the record (`map.json`) of the only map in the closed
/// installation at `dir`.
fn edit_record(dir: &Path, edit: impl FnOnce(&mut MapRecord)) {
    let dir = DataDir::open(dir).unwrap();
    let mut map = dir.maps().unwrap().pop().unwrap();
    map.update_record(edit).unwrap();
}

/// The `map.json` of the only map in the installation at `dir`.
fn record_file(dir: &Path) -> PathBuf {
    let maps = std::fs::read_dir(dir.join("maps")).unwrap();
    let mut maps = maps.map(|map| map.unwrap().path().join("map.json"));
    maps.find(|file| file.exists()).unwrap()
}

#[tokio::test(start_paused = true)]
async fn two_members_whose_invites_list_only_a_third_connect_and_go_on_without_it() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    // None has a character, as an always-on member: they are online all the
    // same.
    let mut map = Map::new(&network, &dirs, 3).await;
    map.all_connected().await;
    let addresses = map.addresses().await;
    map.members[1].set_presence(vec![pilot(1)]);
    map.members[2].set_presence(vec![pilot(2)]);
    wait_until_shown(&map.members[1], &[(2, false)]).await;
    wait_until_shown(&map.members[2], &[(1, false)]).await;

    map.members.remove(0);
    let first = map.nodes.remove(0);
    first.installation.shutdown().await.unwrap();
    wait_for_peer(&map.members[0], &addresses[0], Kind::Unreachable).await;
    add_system(&map.members[0], 31000002).await;
    add_system(&map.members[1], 31000003).await;
    map.converge().await;
    assert_eq!(
        systems(&map.members[0]).await,
        [31000001, 31000002, 31000003]
    );
    map.all_connected().await;
    map.shutdown().await;
}

#[tokio::test(start_paused = true)]
async fn eleven_members_each_connect_to_every_other_and_stay_so() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let map = Map::new(&network, &dirs, 11).await;
    map.all_connected().await;
    tokio::time::sleep(SURPLUS_GRACE * 3).await;
    assert!(map.members.iter().all(|m| sessions(m) == 10));
    map.shutdown().await;
}

#[tokio::test(start_paused = true)]
async fn thirty_members_settle_at_about_ten_sessions_and_still_share_everything() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let map = Map::new(&network, &dirs, 30).await;
    for (id, member) in (0..).zip(&map.members) {
        member.set_presence(vec![pilot(id)]);
    }
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(300) {
        let most = map.members.iter().map(sessions).max();
        assert!(most <= Some(MAX_SESSIONS), "{most:?}");
        tokio::time::sleep(Duration::from_millis(500)).await;
    }

    // It is quiet now: nobody closes a session only for others to dial
    // again.
    let dials = || -> u64 { map.nodes.iter().map(|n| n.transport.dials()).sum() };
    let before = dials();
    let counts: Vec<usize> = map.members.iter().map(sessions).collect();
    tokio::time::sleep(Duration::from_secs(300)).await;
    let settled = TARGET_SESSIONS - 1..=TARGET_SESSIONS;
    assert!(counts.iter().all(|n| settled.contains(n)), "{counts:?}");
    assert!(dials() - before <= 5, "{} dials", dials() - before);

    let everyone = |but: u64| -> Vec<(u64, bool)> {
        let others = (0..30).filter(|id| *id != but);
        others.map(|id| (id, false)).collect()
    };
    for (id, member) in (0..).zip(&map.members) {
        wait_until_shown(member, &everyone(id)).await;
    }
    for (i, member) in (0..).zip(&map.members) {
        add_system(member, 31000100 + i).await;
    }
    map.converge().await;
    assert_eq!(systems(&map.members[7]).await.len(), 31);
    map.shutdown().await;
}

#[tokio::test(start_paused = true)]
async fn a_joiner_whose_invite_lists_only_a_full_member_gets_the_map_and_finds_another() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let map = Map::new(&network, &dirs, 2).await;
    map.all_connected().await;
    let addresses = map.addresses().await;
    let full = &map.members[0];
    let mut peers = Vec::new();
    for i in 0..MAX_SESSIONS - 1 {
        let mut peer = FakePeer::connect(&network, full, &format!("peer {i}")).await;
        peer.send_presence(Vec::new()).await;
        peers.push(peer);
    }
    eventually("the member to be full", || async {
        sessions(full) == MAX_SESSIONS
    })
    .await;

    let joining = Instant::now();
    let node = Node::open(&network, &dirs, "joiner").await;
    let joiner = node.installation.join(invite_to(full).await).await.unwrap();
    wait_for_peer(&joiner, &addresses[0], Kind::Connected).await;
    converge(&[&joiner, full]).await;
    assert!(joining.elapsed() < SURPLUS_GRACE);
    assert!(sessions(full) <= MAX_SESSIONS);
    wait_for_peer(&joiner, &addresses[1], Kind::Connected).await;

    // Later, it is back at the target.
    tokio::time::sleep(SURPLUS_GRACE * 2).await;
    assert_eq!(sessions(full), TARGET_SESSIONS);
    node.installation.shutdown().await.unwrap();
    map.shutdown().await;
}

#[tokio::test(start_paused = true)]
async fn two_separate_groups_join_up_once_one_holds_an_address_of_the_other() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let pair = Map::new(&network, &dirs, 2).await;
    pair.converge().await;
    let map_id = pair.members[0].map_id();
    let addresses = pair.addresses().await;
    pair.shutdown().await;
    // They have never heard of each other.
    for node in ["m0", "m1"] {
        edit_record(&dirs.path(node), |r| {
            r.known_peers.clear();
            r.known_seen.clear();
        });
    }
    let mut groups = Vec::new();
    for (i, first) in ["m0", "m1"].into_iter().enumerate() {
        let node = Node::open(&network, &dirs, first).await;
        let member = node.installation.member(map_id).unwrap();
        let mut group = Map {
            nodes: vec![node],
            members: vec![member],
        };
        for n in 1..11 {
            let node = Node::open(&network, &dirs, &format!("group {i} {n}")).await;
            let invite = invite_to(&group.members[0]).await;
            (group.members).push(node.installation.join(invite).await.unwrap());
            group.nodes.push(node);
        }
        group.all_connected().await;
        groups.push(group);
    }
    let [ours, mut theirs] = <[Map; 2]>::try_from(groups).ok().unwrap();
    for (id, member) in (0..).zip(ours.members.iter().chain(&theirs.members)) {
        member.set_presence(vec![pilot(id)]);
    }

    // One of them gets a saved address of the other group, but can't reach
    // it when it starts: by the time it can, it has all the sessions it
    // wants.
    let last = theirs.nodes.pop().unwrap();
    theirs.members.pop();
    last.installation.shutdown().await.unwrap();
    let dir = dirs.path("group 1 10");
    edit_record(&dir, |r| {
        let last_heard_at = now().duration_since(UNIX_EPOCH).unwrap().as_millis() as u64;
        let seen = SeenOnline {
            last_heard_at,
            hours: 1,
        };
        let addr = addresses[0].as_str().to_owned();
        r.heard_of.insert(addr, seen);
    });
    let transport = TestTransport::new(&network);
    transport.set_blocked(true);
    let installation = Installation::open(&dir, transport.clone()).await.unwrap();
    let member = installation.member(map_id).unwrap();
    eventually("the saved address to be tried", || async {
        transport.dials() >= 11
    })
    .await;
    // Its own group dials it.
    member.set_presence(vec![pilot(21)]);
    theirs.nodes.push(Node {
        installation,
        transport: transport.clone(),
    });
    theirs.members.push(member);
    theirs.all_connected().await;
    transport.set_blocked(false);
    assert_eq!(shown(&ours.members[3]).len(), 10);

    let everyone = async {
        for member in ours.members.iter().chain(&theirs.members) {
            let mut presence = member.presence();
            let all = presence.wait_for(|p| p.iter().filter(|c| !c.stale).count() == 21);
            all.await.unwrap();
        }
    };
    tokio::time::timeout(Duration::from_secs(40 * 60), everyone)
        .await
        .expect("the groups join up within about half an hour");
    add_system(&ours.members[5], 31000002).await;
    let all: Vec<&Member> = ours.members.iter().chain(&theirs.members).collect();
    converge(&all).await;
    ours.shutdown().await;
    theirs.shutdown().await;
}

#[tokio::test(start_paused = true)]
async fn a_member_that_quits_disappears_everywhere_and_one_that_vanishes_goes_stale_on_time() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let map = Map::new(&network, &dirs, 24).await;
    map.converge().await;
    tokio::time::sleep(Duration::from_secs(120)).await;
    let mut quits = FakePeer::connect(&network, &map.members[3], "quits").await;
    quits.send_presence(vec![pilot(1)]).await;
    let mut vanishes = FakePeer::connect(&network, &map.members[3], "vanishes").await;
    vanishes.send_presence(vec![pilot(2)]).await;
    let reported = Instant::now();
    for member in &map.members {
        wait_until_shown(member, &[(1, false), (2, false)]).await;
    }
    // Two hops, a second each at most.
    assert!(reported.elapsed() < Duration::from_secs(5));

    let gone = quits.own_entry(Presence::Gone);
    quits.send_online(vec![gone]).await;
    drop(quits);
    drop(vanishes);
    wait_until_shown(&map.members[3], &[(2, true)]).await;
    for member in &map.members {
        eventually("the one that quit to disappear", || async {
            shown(member).iter().all(|(id, _)| *id == 2)
        })
        .await;
    }
    assert!(reported.elapsed() < Duration::from_secs(10));

    let slack = Duration::from_secs(1);
    let others = || (map.members.iter().enumerate()).filter(|(i, _)| *i != 3);
    tokio::time::sleep_until(reported + PRESENCE_STALE_AFTER - slack).await;
    assert!(others().all(|(_, m)| shown(m) == [(2, false)]));
    tokio::time::sleep_until(reported + PRESENCE_STALE_AFTER + slack).await;
    assert!(map.members.iter().all(|m| shown(m) == [(2, true)]));
    tokio::time::sleep_until(reported + PRESENCE_EXPIRES_AFTER - slack).await;
    assert!(map.members.iter().all(|m| shown(m) == [(2, true)]));
    tokio::time::sleep_until(reported + PRESENCE_EXPIRES_AFTER + slack).await;
    assert!(map.members.iter().all(|m| shown(m).is_empty()));
    map.shutdown().await;
}

/// The next message that isn't one of the kind every session has.
async fn next_other(peer: &mut FakePeer) -> Option<PeerMsg> {
    loop {
        match peer.reader.read().await {
            Ok(PeerMsg::Online(_) | PeerMsg::Sync(_) | PeerMsg::Kills(_)) => {}
            Ok(msg) => return Some(msg),
            Err(_) => return None,
        }
    }
}

#[tokio::test(start_paused = true)]
async fn a_peer_whose_session_is_closed_as_surplus_is_told_and_stays_online_here() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let map = Map::new(&network, &dirs, 1).await;
    let member = &map.members[0];
    let mut peers = Vec::new();
    for i in 0..=TARGET_SESSIONS as u64 {
        let mut peer = FakePeer::connect(&network, member, &format!("peer {i}")).await;
        peer.send_presence(vec![pilot(i)]).await;
        peers.push(peer);
    }
    let all: Vec<(u64, bool)> = (0..=TARGET_SESSIONS as u64).map(|i| (i, false)).collect();
    wait_until_shown(member, &all).await;
    assert_eq!(sessions(member), TARGET_SESSIONS + 1);

    eventually_within(SURPLUS_GRACE * 2, "one to be closed", || async {
        sessions(member) == TARGET_SESSIONS
    })
    .await;
    let closed = Instant::now();
    let states = member.peers();
    let index = (peers.iter())
        .position(|p| states[&p.addr].state != PeerState::Connected)
        .unwrap();
    let mut surplus = peers.remove(index);
    assert_eq!(states[&surplus.addr].state, PeerState::OnlineIndirect);
    assert_eq!(next_other(&mut surplus).await, Some(PeerMsg::Surplus));
    assert_eq!(next_other(&mut surplus).await, None);

    // Another peer passes its reports on from now on.
    let mut last = Instant::now();
    while closed.elapsed() < Duration::from_secs(300) {
        assert_eq!(shown(member), all);
        assert!(peer_is(member, &surplus.addr, Kind::OnlineIndirect));
        tokio::time::sleep(Duration::from_secs(1)).await;
        if last.elapsed() >= Duration::from_secs(60) {
            last = Instant::now();
            let passed_on = surplus.own_entry(Presence::Online(vec![pilot(index as u64)]));
            for peer in &mut peers {
                let id = peer.addr.clone();
                let own = (0..=TARGET_SESSIONS as u64)
                    .find(|i| MemoryNetwork::address_of(&format!("peer {i}")) == id);
                let own = peer.own_entry(Presence::Online(vec![pilot(own.unwrap())]));
                peer.send_online(vec![own, passed_on.clone()]).await;
            }
        }
    }
    assert_eq!(map.nodes[0].transport.dials(), 0);
    map.shutdown().await;
}

#[tokio::test(start_paused = true)]
async fn a_member_told_that_its_session_is_surplus_does_not_redial_at_once() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let map = Map::new(&network, &dirs, 1).await;
    let member = &map.members[0];
    let mut full = FakePeer::connect(&network, member, "full").await;
    full.send_presence(vec![pilot(1)]).await;
    wait_until_shown(member, &[(1, false)]).await;

    full.send_msg(&PeerMsg::Surplus).await;
    wait_for_peer(member, &full.addr, Kind::OnlineIndirect).await;
    let closed = Instant::now();
    tokio::time::sleep(REDIAL_INTERVAL - Duration::from_secs(1)).await;
    assert_eq!(shown(member), [(1, false)]);
    assert!(peer_is(member, &full.addr, Kind::OnlineIndirect));
    assert_eq!(map.nodes[0].transport.dials(), 0);
    tokio::time::sleep_until(closed + REDIAL_INTERVAL + Duration::from_secs(1)).await;
    assert_eq!(map.nodes[0].transport.dials(), 1);
    // It hears no more of it: nobody else is connected.
    tokio::time::sleep_until(closed + PRESENCE_STALE_AFTER).await;
    assert_eq!(shown(member), [(1, true)]);
    assert!(peer_is(member, &full.addr, Kind::Unreachable));
    map.shutdown().await;
}

#[tokio::test(start_paused = true)]
async fn after_a_restart_a_member_connects_through_an_address_it_only_heard_of() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let map = Map::new(&network, &dirs, 3).await;
    map.converge().await;
    let map_id = map.members[0].map_id();
    let addresses = map.addresses().await;
    map.shutdown().await;
    // As if the last two had never met.
    for (node, other) in [("m1", 2), ("m2", 1)] {
        edit_record(&dirs.path(node), |r| {
            r.known_peers.retain(|a| a != addresses[other].as_str());
            r.known_seen.clear();
            r.heard_of.clear();
        });
    }

    // The second hears of the third, which it can't reach.
    let b = Node::open(&network, &dirs, "m1").await;
    let map_b = b.installation.member(map_id).unwrap();
    let mut peer = FakePeer::connect(&network, &map_b, "fake").await;
    let own = peer.own_entry(Presence::Online(Vec::new()));
    let third = listed(&addresses[2], (9, 1), Presence::Online(Vec::new()));
    peer.send_online(vec![own, third]).await;
    eventually("the third to be dialed", || async {
        b.transport.dials() >= 2
    })
    .await;
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert!(!map_b.known_peers().contains(&addresses[2]));
    assert!(
        !map_b.peers().contains_key(&addresses[2]),
        "not shown before it connects"
    );
    eventually_within(
        Duration::from_secs(120),
        "the third to be saved",
        || async {
            let record = std::fs::read_to_string(record_file(&dirs.path("m1"))).unwrap();
            let heard_of = record.split("\"heard_of\"").nth(1);
            heard_of.is_some_and(|text| text.contains(addresses[2].as_str()))
        },
    )
    .await;
    drop(peer);
    b.installation.shutdown().await.unwrap();

    // Later, only the third is online.
    let c = Node::open(&network, &dirs, "m2").await;
    let map_c = c.installation.member(map_id).unwrap();
    map_c.wait_for_onion_service().await.unwrap();
    let b = Node::open(&network, &dirs, "m1").await;
    let map_b = b.installation.member(map_id).unwrap();
    wait_for_peer(&map_b, &addresses[2], Kind::Connected).await;
    assert_eq!(map_b.known_peers()[0], addresses[2]);
    assert_eq!(c.transport.dials(), 1, "it knew only the first");
    b.installation.shutdown().await.unwrap();
    c.installation.shutdown().await.unwrap();
}

/// A lone member that a peer named "fake" connected to and dropped, and
/// that has dialed it `dials` times since.
async fn dropped_by_a_peer(network: &MemoryNetwork, dirs: &Dirs, dials: u64) -> (Map, OnionAddr) {
    let map = Map::new(network, dirs, 1).await;
    let mut peer = FakePeer::connect(network, &map.members[0], "fake").await;
    peer.send_presence(Vec::new()).await;
    let addr = peer.addr.clone();
    wait_for_peer(&map.members[0], &addr, Kind::Connected).await;
    drop(peer);
    wait_for_peer(&map.members[0], &addr, Kind::Unreachable).await;
    let transport = &map.nodes[0].transport;
    eventually_within(REDIALS, "the dials", || async {
        transport.dials() == dials
    })
    .await;
    (map, addr)
}

#[tokio::test(start_paused = true)]
async fn an_unreachable_peer_is_dialed_ever_less_often_until_it_connects_again() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (map, _) = dropped_by_a_peer(&network, &dirs, 1).await;
    let transport = &map.nodes[0].transport;
    let mut last = Instant::now();
    for (n, wait) in (2..).zip([60, 120, 240, 480, 900, 900]) {
        let wait = Duration::from_secs(wait);
        tokio::time::sleep_until(last + wait - Duration::from_secs(1)).await;
        // (About every half hour it is also tried as an address off the
        // online list.)
        let early = transport.dials() - (n - 1);
        tokio::time::sleep_until(last + wait + Duration::from_secs(1)).await;
        assert!(early <= 1 && transport.dials() >= n, "dial {n}");
        if early == 1 {
            break;
        }
        last += wait;
    }

    // Connecting starts it over.
    let peer = FakePeer::connect(&network, &map.members[0], "fake").await;
    wait_for_peer(&map.members[0], &peer.addr, Kind::Connected).await;
    let dials = transport.dials();
    let addr = peer.addr.clone();
    drop(peer);
    wait_for_peer(&map.members[0], &addr, Kind::Unreachable).await;
    tokio::time::sleep(REDIAL_INTERVAL + Duration::from_secs(1)).await;
    assert_eq!(transport.dials(), dials + 1);
    map.shutdown().await;
}

#[tokio::test(start_paused = true)]
async fn an_unreachable_peer_is_dialed_at_once_when_a_connected_peer_lists_it() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    // The next dial is 4 minutes after the third.
    let (map, addr) = dropped_by_a_peer(&network, &dirs, 3).await;
    let transport = &map.nodes[0].transport;
    tokio::time::sleep(REDIAL_INTERVAL).await;
    let mut other = FakePeer::connect(&network, &map.members[0], "other").await;
    let own = other.own_entry(Presence::Online(Vec::new()));
    let listing = listed(&addr, (1, 9), Presence::Online(Vec::new()));
    other.send_online(vec![own, listing]).await;
    let listed_at = Instant::now();
    eventually("a dial", || async { transport.dials() == 4 }).await;
    assert!(listed_at.elapsed() < Duration::from_secs(1));
    // It is online, only not for this member.
    assert!(peer_is(&map.members[0], &addr, Kind::OnlineIndirect));

    // Being listed again doesn't start it over again.
    for seq in 10..13 {
        tokio::time::sleep(Duration::from_secs(20)).await;
        let own = other.own_entry(Presence::Online(Vec::new()));
        let again = listed(&addr, (1, seq), Presence::Online(Vec::new()));
        other.send_online(vec![own, again]).await;
    }
    tokio::time::sleep(Duration::from_secs(20)).await;
    assert_eq!(transport.dials(), 5, "after a minute, then two");
    map.shutdown().await;
}

#[tokio::test(start_paused = true)]
async fn an_unreachable_peer_is_dialed_at_once_when_the_computer_wakes_up() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (map, _) = dropped_by_a_peer(&network, &dirs, 3).await;
    let transport = &map.nodes[0].transport;
    tokio::time::sleep(Duration::from_secs(15)).await;
    assert_eq!(transport.dials(), 3);
    // An hour that the timers didn't notice.
    let hour = 60 * 60 * 1000;
    map.nodes[0].installation.set_clock_ahead(hour);
    let woke = Instant::now();
    eventually("a dial", || async { transport.dials() == 4 }).await;
    assert!(woke.elapsed() <= Duration::from_secs(10));
    map.shutdown().await;
}

/// `n` members nobody knows, listed as online.
fn made_up(range: std::ops::Range<u32>) -> Vec<OnlineEntry> {
    let entry = |n| {
        let addr = MemoryNetwork::address_of(&format!("made up {n}"));
        listed(&addr, (1, 1), Presence::Online(Vec::new()))
    };
    range.map(entry).collect()
}

#[tokio::test(start_paused = true)]
async fn made_up_addresses_are_dialed_only_so_fast_and_push_out_no_known_peer() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let map = Map::new(&network, &dirs, 2).await;
    map.all_connected().await;
    let known = map.members[0].known_peers();
    let transport = &map.nodes[0].transport;
    let mut peer = FakePeer::connect(&network, &map.members[0], "liar").await;
    let own = peer.own_entry(Presence::Online(Vec::new()));
    peer.send_online(vec![own]).await;
    wait_for_peer(&map.members[0], &peer.addr, Kind::Connected).await;
    let before = transport.dials();
    let start = Instant::now();
    for i in 0..300 {
        peer.send_online(made_up(100 * i..100 * (i + 1))).await;
        tokio::time::sleep(Duration::from_secs(1)).await;
        let most = u64::from(HEARD_OF_DIAL_BURST)
            + start.elapsed().as_secs() / HEARD_OF_DIAL_INTERVAL.as_secs()
            + 1;
        let dials = transport.dials() - before;
        assert!(dials <= most, "{dials} dials in {:?}", start.elapsed());
    }
    assert!(peer_is(&map.members[0], &known[0], Kind::Connected));
    assert_eq!(map.members[0].known_peers()[1..], known);
    map.shutdown().await;
    edit_record(&dirs.path("m0"), |r| {
        let saved = r.heard_of.len();
        assert!((1..=MAX_FROM_ONE_PEER).contains(&saved), "{saved}");
    });
}

#[tokio::test(start_paused = true)]
async fn only_ten_addresses_heard_of_are_dialed_at_once() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let map = Map::new(&network, &dirs, 1).await;
    map.nodes[0].transport.hold_dials();
    let mut peer = FakePeer::connect(&network, &map.members[0], "liar").await;
    let own = peer.own_entry(Presence::Online(Vec::new()));
    peer.send_online(vec![own]).await;
    for _ in 0..5 {
        peer.send_online(made_up(0..50)).await;
        tokio::time::sleep(Duration::from_secs(10)).await;
    }
    let dials = map.nodes[0].transport.dials();
    assert!((3..=HEARD_OF_DIALS as u64).contains(&dials), "{dials}");
    map.shutdown().await;
}

#[tokio::test(start_paused = true)]
async fn a_report_is_passed_on_with_its_age_but_not_back_to_whom_it_came_from() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let map = Map::new(&network, &dirs, 1).await;
    let mut one = FakePeer::connect(&network, &map.members[0], "one").await;
    let own = one.own_entry(Presence::Online(Vec::new()));
    let far = MemoryNetwork::address_of("far");
    let mut entry = listed(&far, (4, 2), Presence::Online(vec![pilot(5)]));
    entry.age_ms = 40_000;
    one.send_online(vec![own, entry.clone()]).await;
    wait_until_shown(&map.members[0], &[(5, false)]).await;
    tokio::time::sleep(Duration::from_secs(10)).await;

    let mut two = FakePeer::connect(&network, &map.members[0], "two").await;
    let list = two.next_online().await.unwrap();
    let members: Vec<[u8; 32]> = list.iter().map(|e| e.member).collect();
    assert_eq!(
        members[..2],
        [two.target.public_key(), one.addr.public_key()]
    );
    let passed_on = list.iter().find(|e| e.member == far.public_key()).unwrap();
    assert_eq!(passed_on.snapshot, entry.snapshot);
    assert!((50_000..51_000).contains(&passed_on.age_ms));

    // An older one isn't, nor is it taken in.
    let own = two.own_entry(Presence::Online(Vec::new()));
    let old = listed(&far, (4, 1), Presence::Gone);
    two.send_online(vec![own, old]).await;
    let until = Instant::now() + Duration::from_secs(30);
    while let Ok(Some(entries)) = tokio::time::timeout_at(until, one.next_online()).await {
        assert!(entries.iter().all(|e| e.member != far.public_key()));
    }
    assert_eq!(shown(&map.members[0]), [(5, false)]);
    map.shutdown().await;
}
