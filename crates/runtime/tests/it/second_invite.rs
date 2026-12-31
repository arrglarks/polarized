//! Joining with an invite to a map the installation is in already (#706): its
//! addresses become known peers, and nothing else about the member changes.

use std::sync::Arc;
use std::time::Duration;

use crate::common::*;
use polarized_core::SigningPublicKey;
use polarized_net::Presence;
use polarized_runtime::{
    AccessPolicy, Installation, Invite, JoinError, JoinOutcome, Member, MemoryNetwork, OnionAddr,
    REDIAL_INTERVAL, TARGET_SESSIONS,
};
use tokio::sync::Barrier;

fn addr(nickname: &str) -> OnionAddr {
    MemoryNetwork::address_of(nickname)
}

/// An invite to the map `invite` is for that lists `addresses` instead.
fn listing(invite: &Invite, addresses: &[&OnionAddr]) -> Invite {
    let addresses = addresses.iter().map(|a| (*a).clone()).collect();
    let (map_id, secret) = (invite.map_id(), invite.secret().clone());
    Invite::new(map_id, secret, name("Another name"), addresses).unwrap()
}

/// Joins with a second `invite`: how many addresses that added.
async fn add_addresses(installation: &Installation, invite: Invite) -> usize {
    match installation.join(invite).await.unwrap().outcome {
        JoinOutcome::AddedAddresses(added) => added,
        JoinOutcome::NewMap => panic!("it was in the map already"),
    }
}

/// Restarts `node`, whose data is in `dir`.
async fn restart(network: &MemoryNetwork, dirs: &Dirs, node: Node, dir: &str) -> (Node, Member) {
    node.installation.shutdown().await.unwrap();
    let node = Node::open(network, dirs, dir).await;
    let member = node.installation.members().pop().unwrap();
    (node, member)
}

/// A map whose member "b" knows only "a", which is offline, while "c" is
/// online and has the map. Neither "b" nor "c" has heard of the other.
async fn only_c_online(network: &MemoryNetwork, dirs: &Dirs) -> (Node, Member, Node, Member) {
    let (a, map_a, b, _) = shared_map(network, dirs).await;
    b.installation.shutdown().await.unwrap();
    let c = Node::open(network, dirs, "c").await;
    let map_c = c.installation.join(invite_to(&map_a).await).await;
    let map_c = map_c.unwrap().member;
    converge(&[&map_a, &map_c]).await;
    a.installation.shutdown().await.unwrap();
    let b = Node::open(network, dirs, "b").await;
    let map_b = b.installation.members().pop().unwrap();
    (b, map_b, c, map_c)
}

#[tokio::test(start_paused = true)]
async fn a_member_whose_known_peers_are_all_offline_connects_through_a_second_invite() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (b, map_b, c, map_c) = only_c_online(&network, &dirs).await;
    add_system(&map_c, 31000002).await;
    let addr_a = map_b.known_peers()[0].clone();
    wait_for_peer(&map_b, &addr_a, Kind::Unreachable).await;
    let (own, addr_c) = (address(&map_b).await, address(&map_c).await);

    let invite = map_c.invite().await.unwrap();
    assert_eq!(invite.addresses(), [addr_c.clone(), addr_a.clone()]);
    assert_eq!(add_addresses(&b.installation, invite).await, 1);
    assert_eq!(map_b.known_peers(), [addr_a.clone(), addr_c.clone()]);
    wait_for_peer(&map_b, &addr_c, Kind::Connected).await;
    converge(&[&map_b, &map_c]).await;
    assert_eq!(systems(&map_b).await, [31000001, 31000002]);
    assert_eq!(address(&map_b).await, own);
    b.installation.shutdown().await.unwrap();
    c.installation.shutdown().await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn a_map_that_never_arrived_arrives_through_a_second_invite() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let a = Node::open(&network, &dirs, "a").await;
    let map_a = a.installation.create_map(name("Chain")).await.unwrap();
    add_system(&map_a, 31000001).await;
    let b = Node::open(&network, &dirs, "b").await;
    let (gone, addr_a) = (addr("gone"), address(&map_a).await);
    let first = listing(&map_a.invite().await.unwrap(), &[&gone]);
    let map_b = b.installation.join(first).await.unwrap().member;
    wait_for_peer(&map_b, &gone, Kind::Unreachable).await;
    assert!(map_b.state().await.is_err(), "it hasn't arrived");

    let second = map_a.invite().await.unwrap();
    assert_eq!(add_addresses(&b.installation, second).await, 1);
    converge(&[&map_a, &map_b]).await;
    assert_eq!(map_b.known_peers(), [addr_a, gone]);
    a.installation.shutdown().await.unwrap();
    b.installation.shutdown().await.unwrap();
}

/// "a", alone in a map whose known peers are `known`, all offline.
async fn alone(network: &MemoryNetwork, dirs: &Dirs, known: &[&OnionAddr]) -> (Node, Member) {
    let a = Node::open(network, dirs, "a").await;
    let map = a.installation.create_map(name("Chain")).await.unwrap();
    add_system(&map, 31000001).await;
    a.installation.shutdown().await.unwrap();
    edit_record(&dirs.path("a"), |r| {
        r.known_peers = known.iter().map(|a| a.as_str().to_owned()).collect();
    });
    let a = Node::open(network, dirs, "a").await;
    let map = a.installation.members().pop().unwrap();
    map.wait_for_onion_service().await.unwrap();
    (a, map)
}

#[tokio::test(start_paused = true)]
async fn new_addresses_come_after_the_known_peers_also_after_a_restart() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let [one, two, three, four] = ["one", "two", "three", "four"].map(addr);
    let (a, map) = alone(&network, &dirs, &[&one, &two]).await;
    let invite = map.invite().await.unwrap();

    let second = listing(&invite, &[&three, &two, &four, &three]);
    assert_eq!(add_addresses(&a.installation, second.clone()).await, 2);
    let expected = [one, two, three, four];
    assert_eq!(map.known_peers(), expected);
    assert_eq!(add_addresses(&a.installation, second).await, 0);
    assert_eq!(map.known_peers(), expected);

    let (a, map) = restart(&network, &dirs, a, "a").await;
    assert_eq!(map.known_peers(), expected);
    a.installation.shutdown().await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn nothing_but_the_known_peers_changes() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map) = alone(&network, &dirs, &[]).await;
    map.set_switch(1, true).await.unwrap();
    let invite = map.invite().await.unwrap();
    a.installation.shutdown().await.unwrap();
    let record = || {
        let mut record = None;
        edit_record(&dirs.path("a"), |r| record = Some(r.clone()));
        record.unwrap()
    };
    let before = record();

    let a = Node::open(&network, &dirs, "a").await;
    let map = a.installation.members().pop().unwrap();
    let state = map.state().await.unwrap();
    let new = addr("new");
    let own = invite.addresses()[0].clone();
    let second = listing(&invite, &[&new, &own]);
    assert_eq!(add_addresses(&a.installation, second).await, 1);
    assert_eq!(map.state().await.unwrap(), state);
    assert_eq!(address(&map).await, own);
    a.installation.shutdown().await.unwrap();
    let mut expected = before;
    expected.known_peers = vec![new.as_str().to_owned()];
    assert_eq!(record(), expected);
}

#[tokio::test(start_paused = true)]
async fn an_invite_that_does_not_match_the_map_is_refused() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map) = alone(&network, &dirs, &[]).await;
    let invite = map.invite().await.unwrap();
    let forged = Invite::new(
        invite.map_id(),
        polarized_net::MapSecret([7; 32]),
        invite.name().clone(),
        vec![addr("new")],
    )
    .unwrap();
    let policy = AccessPolicy::new(vec![98_000_001], vec![]).unwrap();
    let gated = listing(&invite, &[&addr("new")]).with_policy(policy);
    let owner = SigningPublicKey::from_bytes([1; 32]);
    let owned = gated.clone().with_owner_key(owner);

    for invite in [forged, gated, owned] {
        let e = a.installation.join(invite).await.unwrap_err();
        assert!(matches!(e, JoinError::Mismatch), "{e:?}");
        assert!(e.to_string().contains("doesn't match"), "{e}");
    }
    assert!(map.known_peers().is_empty());
    let (a, map) = restart(&network, &dirs, a, "a").await;
    assert!(map.known_peers().is_empty());
    a.installation.shutdown().await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn its_own_address_is_not_added_even_before_its_onion_service_is_up() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map) = alone(&network, &dirs, &[]).await;
    let (own, new) = (address(&map).await, addr("new"));
    let both = listing(&map.invite().await.unwrap(), &[&own, &new]);
    a.installation.shutdown().await.unwrap();

    // It comes up while the invite is waiting for it, or only later.
    for wait in [Duration::ZERO, Duration::from_secs(60)] {
        edit_record(&dirs.path("a"), |r| r.known_peers.clear());
        let transport = TestTransport::new(&network);
        let up = Arc::new(Barrier::new(2));
        transport.gate_next_listen(up.clone());
        let installation = (Installation::open(dirs.path("a"), transport.clone()).await).unwrap();
        let map = installation.members().pop().unwrap();
        let joining = add_addresses(&installation, both.clone());
        let come_up = async {
            tokio::time::sleep(wait).await;
            up.wait().await;
        };
        let (added, _) = tokio::join!(joining, come_up);
        if wait.is_zero() {
            assert_eq!(added, 1);
        }
        assert_eq!(address(&map).await, own);
        eventually("only the other address to be known", || async {
            map.known_peers() == [new.clone()]
        })
        .await;
        eventually("the other address to be dialed", || async {
            transport.dials_to(&new) > 0
        })
        .await;
        assert_eq!(transport.dials_to(&own), 0);
        installation.shutdown().await.unwrap();
        edit_record(&dirs.path("a"), |r| {
            assert_eq!(r.known_peers, [new.as_str()]);
        });
    }
}

#[tokio::test(start_paused = true)]
async fn a_known_peer_waiting_to_be_redialed_is_dialed_at_once() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (known, other) = (addr("known"), addr("other"));
    let (a, map) = alone(&network, &dirs, &[&known, &other]).await;
    let invite = map.invite().await.unwrap();
    // Dialed after 1, 2, 4 and 8 minutes, and then every 15.
    tokio::time::sleep(Duration::from_secs(16 * 60)).await;
    let before = [&known, &other].map(|addr| a.transport.dials_to(addr));

    let second = listing(&invite, &[&known]);
    assert_eq!(add_addresses(&a.installation, second).await, 0);
    tokio::time::sleep(Duration::from_secs(1)).await;
    let dials = || [&known, &other].map(|addr| a.transport.dials_to(addr));
    assert_eq!(dials(), [before[0] + 1, before[1]]);
    // Its backoff has started over.
    tokio::time::sleep(REDIAL_INTERVAL).await;
    assert_eq!(dials(), [before[0] + 2, before[1]]);
    a.installation.shutdown().await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn a_member_with_enough_sessions_saves_the_addresses_without_dialing_them() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map) = alone(&network, &dirs, &[]).await;
    let mut peers = Vec::new();
    for i in 0..TARGET_SESSIONS {
        let peer = FakePeer::connect(&network, &map, &format!("peer {i}")).await;
        wait_for_peer(&map, &peer.addr, Kind::Connected).await;
        peers.push(peer);
    }
    let new: Vec<OnionAddr> = (0..8).map(|i| addr(&format!("new {i}"))).collect();
    let second = listing(&map.invite().await.unwrap(), &Vec::from_iter(&new));
    assert_eq!(add_addresses(&a.installation, second).await, new.len());
    assert!(new.iter().all(|addr| map.known_peers().contains(addr)));
    tokio::time::sleep(Duration::from_secs(5)).await;
    assert_eq!(a.transport.dials(), 0);

    // With one session less, it dials one of them.
    let mut lost = peers.pop().unwrap();
    lost.send_online(vec![lost_goodbye(&lost.addr)]).await;
    drop(lost);
    eventually("one of them to be dialed", || async {
        new.iter().any(|addr| a.transport.dials_to(addr) > 0)
    })
    .await;
    a.installation.shutdown().await.unwrap();
}

/// The entry with which the member at `addr` says that it is gone.
fn lost_goodbye(addr: &OnionAddr) -> polarized_net::OnlineEntry {
    listed(addr, (1, 9), Presence::Gone)
}
