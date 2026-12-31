//! Several installations in one process sharing maps over the in-memory
//! transport: invite, join, the handshake, sync, persistence and peer status.

use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use crate::common::*;
use polarized_core::{AccessPolicy, ActorId, MapDocument};
use polarized_net::MapSecret;
use polarized_runtime::{
    AffiliationLookup, BoxFuture, CharacterAffiliation, GateServices, GateTokenCheck, Installation,
    Invite, LoginsUnreadable, LookedUp, LookupUnreachable, MemberError, MemoryNetwork, OwnToken,
    PeerState, REDIAL_INTERVAL, RefusalReason, Status, TokenRejected, Transport, VerifiedToken,
};
use polarized_store::{DataDir, MapRecord};
use tokio::sync::Barrier;

#[tokio::test]
async fn a_joiner_gets_the_creators_map_and_edits_in_either_converge() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let a = Installation::open(dirs.path("a"), network.transport())
        .await
        .unwrap();
    let map_a = a.create_map(name("Chain")).await.unwrap();
    add_system(&map_a, 31000001).await;

    let b = Installation::open(dirs.path("b"), network.transport())
        .await
        .unwrap();
    let map_b = b.join(map_a.invite().await.unwrap()).await.unwrap().member;
    assert_eq!(map_b.map_id(), map_a.map_id());
    assert!(
        !map_b.is_switched_on(1),
        "switches default to off in a joined map"
    );
    converge(&[&map_a, &map_b]).await;
    assert_eq!(systems(&map_b).await, [31000001]);
    assert!(map_a.epoch().is_some());
    assert_eq!(map_b.epoch(), map_a.epoch());

    add_system(&map_b, 31000002).await;
    add_system(&map_a, 31000003).await;
    converge(&[&map_a, &map_b]).await;
    assert_eq!(systems(&map_a).await, [31000001, 31000002, 31000003]);

    a.shutdown().await.unwrap();
    b.shutdown().await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn edits_made_while_disconnected_converge_after_reconnecting() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, b, map_b) = shared_map(&network, &dirs).await;
    let (addr_a, addr_b) = (address(&map_a).await, address(&map_b).await);

    for node in [&a, &b] {
        node.transport.set_blocked(true);
        node.transport.cut();
    }
    wait_for_peer(&map_a, &addr_b, Kind::Unreachable).await;
    wait_for_peer(&map_b, &addr_a, Kind::Unreachable).await;
    add_system(&map_a, 31000002).await;
    add_system(&map_b, 31000003).await;
    tokio::time::sleep(REDIAL_INTERVAL * 2).await;
    assert_eq!(systems(&map_a).await, [31000001, 31000002]);
    assert_eq!(systems(&map_b).await, [31000001, 31000003]);

    for node in [&a, &b] {
        node.transport.set_blocked(false);
    }
    // Two dials have failed, so the next is 2 minutes after the second.
    tokio::time::sleep(REDIAL_INTERVAL * 2).await;
    converge(&[&map_a, &map_b]).await;
    assert_eq!(systems(&map_b).await, [31000001, 31000002, 31000003]);
    a.installation.shutdown().await.unwrap();
    b.installation.shutdown().await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn a_dropped_peer_is_redialed_after_60_seconds() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, b, map_b) = shared_map(&network, &dirs).await;
    let addr_a = address(&map_a).await;
    let addr_b = address(&map_b).await;
    assert_eq!(REDIAL_INTERVAL, Duration::from_secs(60));
    wait_for_peer(&map_b, &addr_a, Kind::Connected).await;

    a.transport.cut();
    b.transport.cut();
    wait_for_peer(&map_a, &addr_b, Kind::Unreachable).await;
    wait_for_peer(&map_b, &addr_a, Kind::Unreachable).await;
    let dropped_at = tokio::time::Instant::now();

    tokio::time::sleep_until(dropped_at + Duration::from_secs(59)).await;
    assert!(peer_is(&map_a, &addr_b, Kind::Unreachable));
    assert!(peer_is(&map_b, &addr_a, Kind::Unreachable));

    tokio::time::sleep_until(dropped_at + Duration::from_secs(61)).await;
    wait_for_peer(&map_a, &addr_b, Kind::Connected).await;
    wait_for_peer(&map_b, &addr_a, Kind::Connected).await;
    add_system(&map_a, 31000002).await;
    converge(&[&map_a, &map_b]).await;
    a.installation.shutdown().await.unwrap();
    b.installation.shutdown().await.unwrap();
}

/// Every file under `dir`, as paths relative to it.
fn files_under(dir: &Path) -> Vec<String> {
    let mut found = Vec::new();
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries {
            let path = entry.unwrap().path();
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            if path.is_dir() {
                found.extend(
                    files_under(&path)
                        .into_iter()
                        .map(|f| format!("{name}/{f}")),
                );
            } else {
                found.push(name);
            }
        }
    }
    found.sort();
    found
}

fn sync_files(data_dir: &Path) -> Vec<String> {
    files_under(data_dir)
        .into_iter()
        .filter(|f| f.contains("/sync/"))
        .collect()
}

#[tokio::test]
async fn after_a_restart_the_map_peers_and_sync_state_are_kept_and_sync_resumes() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, b, map_b) = shared_map(&network, &dirs).await;
    // A long history, so starting over costs noticeably more.
    for id in 0..300 {
        add_system(&map_a, 30000000 + id).await;
    }
    converge(&[&map_a, &map_b]).await;
    let (addr_a, addr_b) = (address(&map_a).await, address(&map_b).await);
    let map_id = map_a.map_id();
    b.installation.shutdown().await.unwrap();
    assert!(!sync_files(&dirs.path("b")).is_empty());

    // B restarts and dials A at once; only what's new is exchanged.
    add_system(&map_a, 31000002).await;
    let b = Node::open(&network, &dirs, "b").await;
    let map_b = b.installation.member(map_id).unwrap();
    assert_eq!(map_b.known_peers(), std::slice::from_ref(&addr_a));
    assert!(systems(&map_b).await.contains(&30000299));
    converge(&[&map_a, &map_b]).await;
    let resumed = b.transport.bytes_sent();
    b.installation.shutdown().await.unwrap();

    // The same again, without the stored sync state.
    for file in sync_files(&dirs.path("b")) {
        fs::remove_file(dirs.path("b").join(file)).unwrap();
    }
    add_system(&map_a, 31000003).await;
    let b = Node::open(&network, &dirs, "b").await;
    let map_b = b.installation.member(map_id).unwrap();
    converge(&[&map_a, &map_b]).await;
    let from_scratch = b.transport.bytes_sent();
    assert!(
        resumed * 2 < from_scratch,
        "resumed: {resumed} bytes, from scratch: {from_scratch} bytes"
    );

    // A restarts too: it knows B, dials it, and both carry on.
    a.installation.shutdown().await.unwrap();
    let a = Node::open(&network, &dirs, "a").await;
    let map_a = a.installation.member(map_id).unwrap();
    assert_eq!(map_a.known_peers(), std::slice::from_ref(&addr_b));
    add_system(&map_b, 31000004).await;
    converge(&[&map_a, &map_b]).await;
    assert!(systems(&map_a).await.contains(&31000004));
    wait_for_peer(&map_a, &addr_b, Kind::Connected).await;
    a.installation.shutdown().await.unwrap();
    b.installation.shutdown().await.unwrap();
}

#[tokio::test]
async fn a_third_member_joins_from_the_second_ones_invite_and_converges_with_both() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, b, map_b) = shared_map(&network, &dirs).await;
    let (addr_a, addr_b) = (address(&map_a).await, address(&map_b).await);
    wait_for_peer(&map_b, &addr_a, Kind::Connected).await;

    let invite = map_b.invite().await.unwrap();
    assert_eq!(invite.addresses(), [addr_b.clone(), addr_a.clone()]);
    let c = Node::open(&network, &dirs, "c").await;
    let map_c = c.installation.join(invite).await.unwrap().member;
    converge(&[&map_a, &map_b, &map_c]).await;
    let addr_c = address(&map_c).await;
    wait_for_peer(&map_c, &addr_a, Kind::Connected).await;
    wait_for_peer(&map_c, &addr_b, Kind::Connected).await;
    wait_for_peer(&map_a, &addr_c, Kind::Connected).await;

    add_system(&map_c, 31000002).await;
    add_system(&map_a, 31000003).await;
    converge(&[&map_a, &map_b, &map_c]).await;
    assert_eq!(systems(&map_b).await, [31000001, 31000002, 31000003]);
    for node in [a, b, c] {
        node.installation.shutdown().await.unwrap();
    }
}

#[tokio::test]
async fn after_a_restart_an_invite_still_lists_the_members_seen_most_recently_first() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, b, map_b) = shared_map(&network, &dirs).await;
    let (addr_a, addr_b) = (address(&map_a).await, address(&map_b).await);
    wait_for_peer(&map_a, &addr_b, Kind::Connected).await;
    let c = Node::open(&network, &dirs, "c").await;
    let map_c = c
        .installation
        .join(map_a.invite().await.unwrap())
        .await
        .unwrap()
        .member;
    converge(&[&map_a, &map_c]).await;
    let addr_c = address(&map_c).await;
    wait_for_peer(&map_a, &addr_c, Kind::Connected).await;
    let map_id = map_a.map_id();
    for node in [a, b, c] {
        node.installation.shutdown().await.unwrap();
    }

    // A restarts alone: nobody is reachable, but it remembers whom it saw.
    let a = Node::open(&network, &dirs, "a").await;
    let map_a = a.installation.member(map_id).unwrap();
    let invite = map_a.invite().await.unwrap();
    assert_eq!(invite.addresses(), [addr_a, addr_c, addr_b]);
    a.installation.shutdown().await.unwrap();
}

#[tokio::test]
async fn simultaneous_dials_leave_exactly_one_session() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, b, map_b) = shared_map(&network, &dirs).await;
    let (addr_a, addr_b) = (address(&map_a).await, address(&map_b).await);
    wait_for_peer(&map_a, &addr_b, Kind::Connected).await;
    let map_id = map_a.map_id();
    a.installation.shutdown().await.unwrap();
    b.installation.shutdown().await.unwrap();

    // Both restart; each one's first dial waits for the other's.
    let barrier = Arc::new(Barrier::new(2));
    let (ta, tb) = (TestTransport::new(&network), TestTransport::new(&network));
    ta.gate_next_dial(barrier.clone());
    tb.gate_next_dial(barrier);
    let a = Installation::open(dirs.path("a"), ta.clone())
        .await
        .unwrap();
    let b = Installation::open(dirs.path("b"), tb.clone())
        .await
        .unwrap();
    let (map_a, map_b) = (a.member(map_id).unwrap(), b.member(map_id).unwrap());
    wait_for_peer(&map_a, &addr_b, Kind::Connected).await;
    wait_for_peer(&map_b, &addr_a, Kind::Connected).await;

    eventually("one connection to remain", || async {
        ta.open_dialed() + tb.open_dialed() == 1
    })
    .await;
    // The one kept is the one the smaller address dialed.
    let smaller = if addr_a < addr_b { &ta } else { &tb };
    assert_eq!(smaller.open_dialed(), 1);
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(ta.open_dialed() + tb.open_dialed(), 1);
    assert!(peer_is(&map_a, &addr_b, Kind::Connected));
    assert!(peer_is(&map_b, &addr_a, Kind::Connected));

    add_system(&map_b, 31000002).await;
    converge(&[&map_a, &map_b]).await;
    a.shutdown().await.unwrap();
    b.shutdown().await.unwrap();
}

#[tokio::test]
async fn a_wrong_secret_never_gets_the_document_and_nothing_about_the_peer_is_written() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let a = Node::open(&network, &dirs, "a").await;
    let map_a = a.installation.create_map(name("Chain")).await.unwrap();
    add_system(&map_a, 31000001).await;
    let real = map_a.invite().await.unwrap();
    let addr_a = real.addresses()[0].clone();
    let forged = Invite::new(
        real.map_id(),
        MapSecret([9; 32]),
        real.name().clone(),
        real.addresses().to_vec(),
    )
    .unwrap();
    let files_of_a = files_under(&dirs.path("a"));

    let b = Node::open(&network, &dirs, "b").await;
    let map_b = b.installation.join(forged).await.unwrap().member;
    wait_for_peer(&map_b, &addr_a, Kind::Refused).await;
    assert_eq!(
        map_b.peers()[&addr_a].state,
        PeerState::Refused(RefusalReason::NotAMember)
    );
    assert!(matches!(map_b.state().await, Err(MemberError::Read(_))));
    assert_eq!(map_b.epoch(), None);
    let b_files = files_under(&dirs.path("b"));
    assert!(b_files.iter().all(|f| !f.contains("epochs")), "{b_files:?}");
    assert_eq!(map_b.known_peers(), [addr_a]);

    assert!(map_a.peers().is_empty());
    assert!(map_a.known_peers().is_empty());
    assert_eq!(files_under(&dirs.path("a")), files_of_a);
    a.installation.shutdown().await.unwrap();
    b.installation.shutdown().await.unwrap();
}

#[tokio::test]
async fn a_peer_on_another_epoch_is_reported_as_refused_and_nothing_is_exchanged() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let a = Node::open(&network, &dirs, "a").await;
    let map_a = a.installation.create_map(name("Chain")).await.unwrap();
    add_system(&map_a, 31000001).await;
    let invite = map_a.invite().await.unwrap();
    let addr_a = invite.addresses()[0].clone();

    // C holds the same map and secret, but on another epoch.
    let nickname = "pz-other-epoch";
    {
        let dir = DataDir::open(dirs.path("c")).unwrap();
        let actor = ActorId(vec![3; 16]);
        let mut doc = MapDocument::create(invite.map_id(), name("Other"), actor.clone());
        let record = MapRecord {
            map_id: invite.map_id(),
            epoch: Some(doc.id().epoch),
            onion_nickname: nickname.to_owned(),
            actor_id: actor,
            secret: polarized_store::MapSecret(invite.secret().0),
            switches: Default::default(),
            switch_default: false,
            known_peers: vec![addr_a.as_str().to_owned()],
            policy: None,
            gate_drops: Default::default(),
            roles: None,
            presence_shown: Default::default(),
            heard_of: Default::default(),
            known_seen: Default::default(),
        };
        dir.create_map(&record, &doc.save()).unwrap();
    }
    let heads_a = map_a.heads().await.unwrap();
    let c = Node::open(&network, &dirs, "c").await;
    let map_c = c.installation.member(invite.map_id()).unwrap();
    let heads_c = map_c.heads().await.unwrap();
    let addr_c = polarized_runtime::MemoryNetwork::address_of(nickname);

    wait_for_peer(&map_c, &addr_a, Kind::Refused).await;
    wait_for_peer(&map_a, &addr_c, Kind::Refused).await;
    assert!(matches!(
        map_a.peers()[&addr_c].state,
        PeerState::Refused(RefusalReason::EpochMismatch { .. })
    ));
    assert!(matches!(
        map_c.peers()[&addr_a].state,
        PeerState::Refused(RefusalReason::EpochMismatch { .. })
    ));
    assert_eq!(map_a.heads().await.unwrap(), heads_a);
    assert_eq!(map_c.heads().await.unwrap(), heads_c);
    assert_ne!(map_a.epoch(), map_c.epoch());
    assert!(map_a.known_peers().is_empty());
    a.installation.shutdown().await.unwrap();
    c.installation.shutdown().await.unwrap();
    assert!(sync_files(&dirs.path("a")).is_empty());
    assert!(sync_files(&dirs.path("c")).is_empty());
}

#[tokio::test]
async fn leaving_deletes_the_map_and_the_others_see_the_peer_as_unreachable() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, b, map_b) = shared_map(&network, &dirs).await;
    let addr_b = address(&map_b).await;
    wait_for_peer(&map_a, &addr_b, Kind::Connected).await;
    let map_dir = dirs.path("b").join("maps").join(map_b.map_id().to_string());
    assert!(map_dir.exists());

    b.installation.leave(map_b.map_id()).await.unwrap();
    assert!(!map_dir.exists());
    assert!(b.installation.member(map_a.map_id()).is_none());
    assert!(matches!(map_b.state().await, Err(MemberError::Stopped)));
    wait_for_peer(&map_a, &addr_b, Kind::Unreachable).await;
    // Its address is gone for good.
    assert!(
        network
            .transport()
            .dial(map_a.map_id(), &addr_b)
            .await
            .is_err()
    );

    // B can join again later, as a new member.
    let again = b
        .installation
        .join(map_a.invite().await.unwrap())
        .await
        .unwrap()
        .member;
    converge(&[&map_a, &again]).await;
    a.installation.shutdown().await.unwrap();
    b.installation.shutdown().await.unwrap();
}

#[tokio::test]
async fn the_status_stream_reports_peer_states_and_syncs() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, b, map_b) = shared_map(&network, &dirs).await;
    let addr_b = address(&map_b).await;
    wait_for_peer(&map_a, &addr_b, Kind::Connected).await;
    let mut status = map_a.status();

    add_system(&map_b, 31000002).await;
    // The first sync may still be reporting `Synced`. Only one after B's edit
    // arrived is about that edit (#470).
    let written = map_b.heads().await.unwrap();
    next_matching(
        &mut status,
        "B's edit to arrive",
        |s| matches!(s, Status::Changed { heads } if *heads == written),
    )
    .await;
    let synced = next_matching(
        &mut status,
        "Synced with B",
        |s| matches!(s, Status::Synced { peer, .. } if *peer == addr_b),
    )
    .await;
    let Status::Synced { at, .. } = synced else {
        unreachable!()
    };
    assert_eq!(map_a.peers()[&addr_b].synced_at, Some(at));
    assert_eq!(systems(&map_a).await, [31000001, 31000002]);

    b.installation.shutdown().await.unwrap();
    let dropped = next_matching(
        &mut status,
        "B to drop",
        |s| matches!(s, Status::Peer { peer, .. } if *peer == addr_b),
    )
    .await;
    assert!(matches!(
        dropped,
        Status::Peer {
            state: PeerState::Unreachable { .. },
            ..
        }
    ));
    a.installation.shutdown().await.unwrap();
}

fn policy(corp: u32) -> AccessPolicy {
    AccessPolicy::new(vec![corp], vec![99_000_001]).unwrap()
}

#[tokio::test]
async fn an_ungated_map_has_no_policy() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, b, map_b) = shared_map(&network, &dirs).await;
    assert_eq!(map_a.policy(), None);
    assert_eq!(map_b.policy(), None);
    assert_eq!(map_a.invite().await.unwrap().policy(), None);
    a.installation.shutdown().await.unwrap();
    b.installation.shutdown().await.unwrap();
}

/// Gate services that find every character in one corporation, with a login
/// that can prove it: enough to join a gated map with one switched on.
struct InCorp(u32);

impl AffiliationLookup for InCorp {
    fn look_up<'a>(
        &'a self,
        character_ids: &'a [u64],
        _: SystemTime,
    ) -> BoxFuture<'a, Result<LookedUp, LookupUnreachable>> {
        let found = character_ids
            .iter()
            .map(|&character_id| CharacterAffiliation {
                character_id,
                corporation_id: self.0,
                alliance_id: None,
            });
        let looked_up = LookedUp {
            found: found.collect(),
            ..LookedUp::default()
        };
        Box::pin(async move { Ok(looked_up) })
    }
}

impl GateTokenCheck for InCorp {
    fn check<'a>(&'a self, _: &'a str) -> BoxFuture<'a, Result<VerifiedToken, TokenRejected>> {
        Box::pin(async { Err(TokenRejected::Bad) })
    }
}

impl GateServices for InCorp {
    fn own_token(&self, _: u64) -> BoxFuture<'_, Option<OwnToken>> {
        Box::pin(async { None })
    }

    fn can_prove(&self, _: u64) -> BoxFuture<'_, Result<bool, LoginsUnreadable>> {
        Box::pin(async { Ok(true) })
    }

    fn token_checker(&self) -> Box<dyn GateTokenCheck> {
        Box::new(Self(self.0))
    }

    fn affiliations(&self) -> &dyn AffiliationLookup {
        self
    }
}

#[tokio::test]
async fn an_invite_with_an_edited_policy_is_refused_as_not_a_member() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let a = Node::open(&network, &dirs, "a").await;
    let map_a = a
        .installation
        .create_gated_map_for(name("Chain"), policy(98_000_001), &[90_000_001])
        .await
        .unwrap();
    let real = map_a.invite().await.unwrap();
    let addr_a = real.addresses()[0].clone();
    let edited = Invite::new(
        real.map_id(),
        real.secret().clone(),
        real.name().clone(),
        real.addresses().to_vec(),
    )
    .unwrap()
    .with_policy(policy(98_000_002))
    .with_owner_key(real.owner_key().unwrap());

    let b = Node::open_gated(&network, &dirs, "b", InCorp(98_000_002)).await;
    // Each with a character switched on, or neither would sync (ADR 0014).
    let map_b = b
        .installation
        .join_switched_on(edited, &[90_000_001])
        .await
        .unwrap()
        .member;
    wait_for_peer(&map_b, &addr_a, Kind::Refused).await;
    assert_eq!(
        map_b.peers()[&addr_a].state,
        PeerState::Refused(RefusalReason::NotAMember)
    );
    assert_eq!(map_b.epoch(), None);
    assert!(map_a.known_peers().is_empty());
    a.installation.shutdown().await.unwrap();
    b.installation.shutdown().await.unwrap();
}

#[tokio::test]
async fn an_invite_with_an_edited_owner_key_is_refused_as_not_a_member() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let a = Node::open(&network, &dirs, "a").await;
    let map_a = a
        .installation
        .create_gated_map_for(name("Chain"), policy(98_000_001), &[90_000_001])
        .await
        .unwrap();
    let real = map_a.invite().await.unwrap();
    let addr_a = real.addresses()[0].clone();
    let spy = polarized_core::SigningKey::generate().public();
    let edited = Invite::new(
        real.map_id(),
        real.secret().clone(),
        real.name().clone(),
        real.addresses().to_vec(),
    )
    .unwrap()
    .with_policy(real.policy().unwrap().clone())
    .with_owner_key(spy);

    let b = Node::open_gated(&network, &dirs, "b", InCorp(98_000_001)).await;
    let map_b = b
        .installation
        .join_switched_on(edited, &[90_000_001])
        .await
        .unwrap()
        .member;
    wait_for_peer(&map_b, &addr_a, Kind::Refused).await;
    assert_eq!(
        map_b.peers()[&addr_a].state,
        PeerState::Refused(RefusalReason::NotAMember)
    );
    assert_eq!(map_b.roles().unwrap().owner(), Some(spy));
    assert!(map_a.known_peers().is_empty());
    a.installation.shutdown().await.unwrap();
    b.installation.shutdown().await.unwrap();
}
