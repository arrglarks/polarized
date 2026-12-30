//! Members also dial the addresses on the map's roster (ADR 0022), so those
//! who were never online together find each other (#719).

use std::collections::BTreeSet;
use std::time::Duration;

use crate::common::*;
use polarized_core::SystemId;
use polarized_net::Presence;
use polarized_runtime::{
    CharacterPresence, MAX_ROSTER_ADDRESSES, MapId, Member, MemoryNetwork, OnionAddr,
    ROSTER_DIAL_BURST, ROSTER_DIAL_INTERVAL, ROSTER_DIALS, Reported, TARGET_SESSIONS,
};
use tokio::time::Instant;

/// Long enough for a few redials in a row.
const REDIALS: Duration = Duration::from_secs(20 * 60);

fn pilot(id: u64) -> CharacterPresence {
    CharacterPresence {
        character_id: id,
        name: format!("Pilot {id}"),
        online: true,
        system: Reported::Known(SystemId(31000001)),
        ship: Reported::Unknown,
    }
}

/// Logs `node` in as character `id`, and waits until that is on `member`'s
/// roster.
async fn join_roster(node: &Node, member: &Member, id: u64) {
    log_in(&node.installation, id, &format!("Pilot {id}")).await;
    member.set_switch(id, true).await.unwrap();
    wait_until_on_roster(member, id).await;
}

async fn wait_until_on_roster(member: &Member, id: u64) {
    eventually(&format!("{id} to be on the roster"), || async {
        let state = member.state().await;
        state.is_ok_and(|s| s.roster.iter().any(|e| e.character_id == id))
    })
    .await;
}

/// A map whose members "a" and "c" have each only ever been online with "b".
/// Each has a character on the roster, and only "c" holds both entries.
struct NeverMet {
    map_id: MapId,
    a: OnionAddr,
    c: OnionAddr,
}

impl NeverMet {
    /// Leaves everyone offline.
    async fn new(network: &MemoryNetwork, dirs: &Dirs) -> Self {
        let a = Node::open(network, dirs, "a").await;
        let map_a = a.installation.create_map(name("Chain")).await.unwrap();
        add_system(&map_a, 31000001).await;
        join_roster(&a, &map_a, 1).await;
        let b = Node::open(network, dirs, "b").await;
        let map_b = (b.installation.join(invite_to(&map_a).await).await).unwrap();
        converge(&[&map_a, &map_b]).await;
        let addr_a = address(&map_a).await;
        a.installation.shutdown().await.unwrap();

        let c = Node::open(network, dirs, "c").await;
        let map_c = (c.installation.join(invite_to(&map_b).await).await).unwrap();
        converge(&[&map_b, &map_c]).await;
        join_roster(&c, &map_c, 3).await;
        converge(&[&map_b, &map_c]).await;
        let addr_c = address(&map_c).await;
        assert!(!map_c.known_peers().contains(&addr_a));
        c.installation.shutdown().await.unwrap();
        b.installation.shutdown().await.unwrap();
        Self {
            map_id: map_a.map_id(),
            a: addr_a,
            c: addr_c,
        }
    }

    async fn open(&self, network: &MemoryNetwork, dirs: &Dirs, name: &str) -> (Node, Member) {
        let node = Node::open(network, dirs, name).await;
        let member = node.installation.member(self.map_id).unwrap();
        (node, member)
    }
}

async fn wait_until_connected(member: &Member, peer: &OnionAddr) {
    eventually_within(REDIALS, &format!("{peer} to connect"), || async {
        peer_is(member, peer, Kind::Connected)
    })
    .await;
}

#[tokio::test(start_paused = true)]
async fn two_members_who_were_each_only_online_with_a_third_find_each_other_without_it() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let map = NeverMet::new(&network, &dirs).await;
    // A gets C's entry from B.
    let (a, map_a) = map.open(&network, &dirs, "a").await;
    let (b, _) = map.open(&network, &dirs, "b").await;
    wait_until_on_roster(&map_a, 3).await;
    b.installation.shutdown().await.unwrap();

    let (c, map_c) = map.open(&network, &dirs, "c").await;
    wait_until_connected(&map_a, &map.c).await;
    wait_until_connected(&map_c, &map.a).await;
    map_a.set_presence(vec![pilot(1)]);
    map_c.set_presence(vec![pilot(3)]);
    for (member, other) in [(&map_a, 3), (&map_c, 1)] {
        eventually("the other's presence", || async {
            let presence = member.presence();
            let shown = presence.borrow();
            shown.iter().any(|p| p.character.character_id == other)
        })
        .await;
    }
    add_system(&map_a, 31000002).await;
    add_system(&map_c, 31000003).await;
    converge(&[&map_a, &map_c]).await;
    assert_eq!(systems(&map_a).await, [31000001, 31000002, 31000003]);
    a.installation.shutdown().await.unwrap();
    c.installation.shutdown().await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn it_is_enough_if_one_of_the_two_dials_the_addresses_on_the_roster() {
    // The other stands in for one with an older version.
    for blocked in ["a", "c"] {
        let network = MemoryNetwork::new();
        let dirs = Dirs::new();
        let map = NeverMet::new(&network, &dirs).await;
        let (a, map_a) = map.open(&network, &dirs, "a").await;
        let (b, _) = map.open(&network, &dirs, "b").await;
        wait_until_on_roster(&map_a, 3).await;
        b.installation.shutdown().await.unwrap();
        a.transport.set_blocked(blocked == "a");
        let (c, map_c) = map.open(&network, &dirs, "c").await;
        c.transport.set_blocked(blocked == "c");
        wait_until_connected(&map_a, &map.c).await;
        wait_until_connected(&map_c, &map.a).await;
        a.installation.shutdown().await.unwrap();
        c.installation.shutdown().await.unwrap();
    }
}

#[tokio::test(start_paused = true)]
async fn an_address_that_arrives_while_the_map_is_running_is_dialed() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let map = NeverMet::new(&network, &dirs).await;
    let (c, map_c) = map.open(&network, &dirs, "c").await;
    c.transport.set_blocked(true);
    map_c.wait_for_onion_service().await.unwrap();
    let (a, map_a) = map.open(&network, &dirs, "a").await;
    tokio::time::sleep(Duration::from_secs(60)).await;
    assert_eq!(a.transport.dials_to(&map.c), 0);

    // B can't reach C, so it doesn't list it as online.
    let (b, _) = map.open(&network, &dirs, "b").await;
    b.transport.set_blocked(true);
    wait_until_connected(&map_a, &map.c).await;
    assert_eq!(a.transport.dials_to(&map.c), 1);
    assert_eq!(map_a.known_peers()[0], map.c);
    for node in [a, b, c] {
        node.installation.shutdown().await.unwrap();
    }
}

/// A lone member, "a", of a map with these on its roster: characters, each
/// with its member's address.
async fn lone_member(
    network: &MemoryNetwork,
    dirs: &Dirs,
    roster: &[(&str, u64)],
) -> (Node, Member) {
    let a = Node::open(network, dirs, "a").await;
    let map = a.installation.create_map(name("Chain")).await.unwrap();
    let map_id = map.map_id();
    a.installation.shutdown().await.unwrap();
    add_to_roster(&dirs.path("a"), roster);
    let a = Node::open(network, dirs, "a").await;
    let map = a.installation.member(map_id).unwrap();
    map.wait_for_onion_service().await.unwrap();
    (a, map)
}

/// Lets `time` pass while `peer` keeps its session open.
async fn stay_connected(peer: &mut FakePeer, time: Duration) {
    let until = Instant::now() + time;
    while Instant::now() < until {
        peer.send_presence(Vec::new()).await;
        tokio::time::sleep(Duration::from_secs(30)).await;
    }
}

#[tokio::test(start_paused = true)]
async fn a_dead_address_is_dialed_once_while_the_member_has_a_session_and_is_not_shown() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    // Its own address and malformed ones aren't dialed, and several
    // characters of one member are one address.
    let own = Node::open(&network, &dirs, "a").await;
    let map = own.installation.create_map(name("Chain")).await.unwrap();
    let (map_id, own_addr) = (map.map_id(), address(&map).await);
    own.installation.shutdown().await.unwrap();
    let dead = MemoryNetwork::address_of("dead");
    let upper = dead.as_str().to_ascii_uppercase();
    let roster = [
        (dead.as_str(), 1),
        (dead.as_str(), 2),
        (upper.as_str(), 3),
        (own_addr.as_str(), 4),
        ("example.com", 5),
        ("", 6),
    ];
    add_to_roster(&dirs.path("a"), &roster);

    let transport = TestTransport::new(&network);
    let installation = polarized_runtime::Installation::open(dirs.path("a"), transport.clone())
        .await
        .unwrap();
    let map = installation.member(map_id).unwrap();
    let mut peer = FakePeer::connect(&network, &map, "peer").await;
    wait_for_peer(&map, &peer.addr, Kind::Connected).await;
    // (From 25 minutes on, one off the online list is dialed anyway.)
    stay_connected(&mut peer, Duration::from_secs(24 * 60)).await;
    let dialed: Vec<_> = transport.dialed().into_iter().map(|(to, _)| to).collect();
    assert_eq!(dialed, std::slice::from_ref(&dead));
    assert!(!map.peers().contains_key(&dead));
    assert!(!map.known_peers().contains(&dead));
    installation.shutdown().await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn without_a_session_a_dead_address_is_dialed_ever_less_often() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let dead = MemoryNetwork::address_of("dead");
    let start = Instant::now();
    let (a, map) = lone_member(&network, &dirs, &[(dead.as_str(), 1)]).await;
    tokio::time::sleep(Duration::from_secs(4 * 60 * 60)).await;
    let dialed = a.transport.dialed();
    // After 1, 2, 4 and 8 minutes, then every 15. Up to 10 are the ones every
    // half hour or so.
    let after = |minutes: u64| {
        let until = start + Duration::from_secs(minutes * 60 + 30);
        dialed.iter().filter(|(_, at)| *at < until).count()
    };
    assert_eq!(
        [after(0), after(1), after(3), after(7), after(15)],
        [1, 2, 3, 4, 5]
    );
    assert!(
        (15..=5 + 15 + 10).contains(&dialed.len()),
        "{}",
        dialed.len()
    );
    assert!(!map.peers().contains_key(&dead));
    a.installation.shutdown().await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn an_address_taken_off_the_roster_is_not_dialed_any_more() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let map = NeverMet::new(&network, &dirs).await;
    let (a, map_a) = map.open(&network, &dirs, "a").await;
    let (b, _) = map.open(&network, &dirs, "b").await;
    wait_until_on_roster(&map_a, 3).await;
    b.installation.shutdown().await.unwrap();
    eventually_within(REDIALS, "C to be dialed again", || async {
        a.transport.dials_to(&map.c) >= 3
    })
    .await;

    edit_document(&dirs.path("b"), |doc| {
        doc.remove_from_roster(map.c.as_str()).unwrap();
    });
    let (b, _) = map.open(&network, &dirs, "b").await;
    eventually_within(REDIALS, "C to be off the roster", || async {
        let roster = map_a.state().await.unwrap().roster;
        roster.iter().all(|e| e.character_id != 3)
    })
    .await;
    b.installation.shutdown().await.unwrap();
    let dials = a.transport.dials_to(&map.c);
    tokio::time::sleep(Duration::from_secs(3 * 60 * 60)).await;
    assert_eq!(a.transport.dials_to(&map.c), dials);
    a.installation.shutdown().await.unwrap();
}

/// `n` addresses of members there aren't.
fn made_up(n: usize) -> Vec<OnionAddr> {
    let address = |i| MemoryNetwork::address_of(&format!("made up {i}"));
    (0..n).map(address).collect()
}

#[tokio::test(start_paused = true)]
async fn a_roster_full_of_made_up_addresses_is_dialed_only_so_fast_and_only_200_of_them() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let addresses = made_up(1000);
    let roster: Vec<_> = (addresses.iter().zip(1..))
        .map(|(addr, id)| (addr.as_str(), id))
        .collect();
    let start = Instant::now();
    let (a, _map) = lone_member(&network, &dirs, &roster).await;
    tokio::time::sleep(Duration::from_secs(6 * 60 * 60)).await;
    let dialed = a.transport.dialed();
    for (n, (_, at)) in dialed.iter().enumerate() {
        let elapsed = (*at - start).as_secs();
        // The last is for the ones every half hour or so.
        let most = u64::from(ROSTER_DIAL_BURST)
            + elapsed / ROSTER_DIAL_INTERVAL.as_secs()
            + elapsed / (25 * 60);
        assert!(n as u64 <= most, "{n} dials in {elapsed} s");
    }
    let distinct: BTreeSet<_> = dialed.iter().map(|(to, _)| to).collect();
    assert!(
        (100..=MAX_ROSTER_ADDRESSES).contains(&distinct.len()),
        "{}",
        distinct.len()
    );
    a.installation.shutdown().await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn dead_addresses_on_the_roster_do_not_hold_up_a_member_that_is_online() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let addresses = made_up(50);
    let roster: Vec<_> = (addresses.iter().zip(1..))
        .map(|(addr, id)| (addr.as_str(), id))
        .collect();
    let (a, map) = lone_member(&network, &dirs, &roster).await;
    a.transport.hold_dials();
    let mut peer = FakePeer::connect(&network, &map, "peer").await;
    // Those before the dials were held have failed.
    stay_connected(&mut peer, Duration::from_secs(10 * 60)).await;
    let before = a.transport.dials();
    stay_connected(&mut peer, Duration::from_secs(10 * 60)).await;
    assert_eq!(
        a.transport.dials(),
        before,
        "{ROSTER_DIALS} are being dialed"
    );

    // More than it wants sessions with: it has one, and dials nine.
    let online: Vec<OnionAddr> = (0..14)
        .map(|i| MemoryNetwork::address_of(&format!("online {i}")))
        .collect();
    let mut entries = vec![peer.own_entry(Presence::Online(Vec::new()))];
    entries.extend((online.iter()).map(|a| listed(a, (1, 1), Presence::Online(Vec::new()))));
    peer.send_online(entries).await;
    tokio::time::sleep(Duration::from_secs(1)).await;
    let dials = online.iter().map(|addr| a.transport.dials_to(addr));
    assert_eq!(dials.sum::<usize>(), TARGET_SESSIONS - 1);
    a.installation.shutdown().await.unwrap();
}
