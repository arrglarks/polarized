//! What a session puts up with from its peer (#471): one that sends too
//! fast is slowed down, and one that falls silent is given up on.

mod common;

use std::time::Duration;

use common::*;
use polarized_core::{ActorId, DocumentId, MapDocument, PeerSyncState, System, SystemId, Timestamp};
use polarized_net::PeerMsg;
use polarized_runtime::{Member, MemoryNetwork, Status};
use tokio::time::Instant;

/// A hand-driven peer's own copy of the map, to make sync messages with.
struct Copy {
    doc: MapDocument,
    sync: PeerSyncState,
}

impl Copy {
    /// Syncs `peer` with `member` until it holds the whole map.
    async fn sync(peer: &mut FakePeer, member: &Member) -> Self {
        let id = DocumentId {
            map_id: member.map_id(),
            epoch: member.epoch().unwrap(),
        };
        let mut copy = Self {
            doc: MapDocument::empty(id, ActorId(vec![7; 16])),
            sync: PeerSyncState::new(),
        };
        while !(copy.doc.is_initialised() && copy.doc.is_in_sync(&copy.sync)) {
            if let Some(bytes) = copy.doc.generate_sync_message(&mut copy.sync) {
                peer.send_msg(&PeerMsg::Sync(bytes)).await;
            }
            if let PeerMsg::Sync(bytes) = peer.reader.read().await.unwrap() {
                copy.doc
                    .receive_sync_message(&mut copy.sync, &bytes)
                    .unwrap();
            }
        }
        copy
    }

    /// Adds system `id`, and returns the sync message that brings it.
    fn add_system(&mut self, id: u32) -> PeerMsg {
        let system = System::new(SystemId(id), Timestamp(1));
        self.doc.put_system(&system).unwrap();
        let bytes = self.doc.generate_sync_message(&mut self.sync);
        PeerMsg::Sync(bytes.expect("a message for each change"))
    }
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
    let mut copy = Copy::sync(&mut peer, &map_a).await;
    let mut status = map_a.status();

    for i in 0..60 {
        let msg = copy.add_system(31000100 + i);
        peer.send_msg(&msg).await;
    }
    let is_change = |s: &Status| matches!(s, Status::Changed { .. });
    next_matching(&mut status, "the flood to arrive", is_change).await;

    add_system(&map_a, 31000002).await;
    let ahead = std::iter::from_fn(|| status.try_recv().ok())
        .filter(is_change)
        .count();
    // Its own change, the peer's being handled when it was made, and one
    // that was waiting already.
    assert!(ahead <= 3, "{ahead} changes by the time it was done");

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
    let mut copy = Copy::sync(&mut peer, &map_a).await;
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
        if let PeerMsg::Sync(bytes) = peer.reader.read().await.unwrap() {
            copy.doc
                .receive_sync_message(&mut copy.sync, &bytes)
                .unwrap();
        }
    }
    assert_eq!(copy.doc.state().unwrap(), map_a.state().await.unwrap());
    a.installation.shutdown().await.unwrap();
}
