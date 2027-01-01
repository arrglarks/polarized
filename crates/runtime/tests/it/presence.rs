//! Presence between members of a map (Decide: presence, #30): each member
//! shows its peers its switched-on characters, in memory only.

use std::path::Path;
use std::time::Duration;

use crate::common::*;
use polarized_core::SystemId;
use polarized_net::{PeerMsg, Presence};
use polarized_runtime::{
    CharacterPresence, Member, MemoryNetwork, PRESENCE_BURST, PeerCharacter, PresenceShown,
    Reported, Ship, ShipShown, Status,
};
use tokio::io::AsyncWriteExt;
use tokio::time::Instant;

fn pilot(id: u64, name: &str, system: Option<u32>) -> CharacterPresence {
    CharacterPresence {
        character_id: id,
        name: name.to_owned(),
        online: system.is_some(),
        system: match system {
            Some(system_id) => Reported::Known(SystemId(system_id)),
            None => Reported::Unknown,
        },
        ship: match system {
            Some(_) => Reported::Known(Ship {
                type_id: 11182,
                name: Some("Cheetah".to_owned()),
            }),
            None => Reported::Unknown,
        },
    }
}

/// Where `member` sees character `id` of a peer: `None` if it doesn't see
/// it, `Some(None)` if it is offline.
fn seen(member: &Member, id: u64) -> Option<Option<u32>> {
    member
        .presence()
        .borrow()
        .iter()
        .find(|p| p.character.character_id == id)
        .map(|p| p.character.system.known().map(|s| s.0))
}

fn entry(member: &Member, id: u64) -> Option<PeerCharacter> {
    member
        .presence()
        .borrow()
        .iter()
        .find(|p| p.character.character_id == id)
        .cloned()
}

async fn wait_seen(member: &Member, id: u64, at: Option<Option<u32>>) {
    eventually(&format!("character {id} to be seen at {at:?}"), || {
        let ok = seen(member, id) == at;
        async move { ok }
    })
    .await;
}

#[tokio::test(start_paused = true)]
async fn a_peer_sees_a_members_characters_on_connecting_and_within_a_second_of_a_change() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let a = Node::open(&network, &dirs, "a").await;
    let map_a = a.installation.create_map(name("Chain")).await.unwrap();
    map_a.set_presence(vec![pilot(1, "Alpha", Some(31000001))]);

    let b = Node::open(&network, &dirs, "b").await;
    let map_b = b
        .installation
        .join(map_a.invite().await.unwrap())
        .await
        .unwrap()
        .member;
    let addr_a = address(&map_a).await;
    wait_for_peer(&map_b, &addr_a, Kind::Connected).await;
    let connected = Instant::now();
    wait_seen(&map_b, 1, Some(Some(31000001))).await;
    assert!(connected.elapsed() < Duration::from_secs(1));
    let heard = entry(&map_b, 1).unwrap();
    assert_eq!(heard.peer, addr_a);
    assert!(!heard.stale);

    for system in [31000002, 31000003] {
        let mut view = map_b.presence();
        let changed = Instant::now();
        map_a.set_presence(vec![pilot(1, "Alpha", Some(system))]);
        // The second change comes right after the first, so it waits out
        // the full second; a millisecond covers timer ordering.
        let at_new_system = view.wait_for(|v| {
            v.iter()
                .any(|p| p.character.system.known().map(|s| s.0) == Some(system))
        });
        tokio::time::timeout_at(
            changed + Duration::from_secs(1) + Duration::from_millis(1),
            at_new_system,
        )
        .await
        .expect("seen within a second")
        .unwrap();
    }
    a.installation.shutdown().await.unwrap();
    b.installation.shutdown().await.unwrap();
}

fn pilots(snapshot: &SelfReport) -> Vec<u64> {
    snapshot.characters.iter().map(|c| c.character_id).collect()
}

/// A member whose characters are no longer listed either said so or has not
/// been heard from for too long.
#[tokio::test(start_paused = true)]
async fn a_member_that_said_goodbye_is_still_heard_of_and_one_that_fell_silent_is_not() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a) = lone_member(&network, &dirs).await;
    let quits = Node::open(&network, &dirs, "quits").await;
    let invite = map_a.invite().await.unwrap();
    let map_quits = quits.installation.join(invite).await.unwrap().member;
    map_quits.set_presence(vec![pilot(1, "Alpha", Some(31000001))]);
    wait_seen(&map_a, 1, Some(Some(31000001))).await;
    let mut crashes = FakePeer::connect(&network, &map_a, "crashes").await;
    crashes
        .send_presence(vec![pilot(7, "Gamma", Some(31000005))])
        .await;
    wait_seen(&map_a, 7, Some(Some(31000005))).await;
    let (quit, crashed) = (address(&map_quits).await, crashes.addr.clone());

    quits.installation.shutdown().await.unwrap();
    wait_seen(&map_a, 1, None).await;
    assert!(map_a.has_report_of(&quit));

    let _ = crashes.writer.shutdown().await;
    drop(crashes);
    wait_for_peer(&map_a, &crashed, Kind::Unreachable).await;
    assert!(map_a.has_report_of(&crashed));
    tokio::time::sleep(Duration::from_secs(601)).await;
    assert!(entry(&map_a, 7).is_none());
    assert!(!map_a.has_report_of(&crashed));
    a.installation.shutdown().await.unwrap();
}

/// A member with one map and no peers yet.
async fn lone_member(network: &MemoryNetwork, dirs: &Dirs) -> (Node, Member) {
    let a = Node::open(network, dirs, "a").await;
    let map = a.installation.create_map(name("Chain")).await.unwrap();
    add_system(&map, 31000001).await;
    (a, map)
}

#[tokio::test(start_paused = true)]
async fn a_new_peer_gets_presence_before_any_sync_message() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a) = lone_member(&network, &dirs).await;
    map_a.set_presence(vec![pilot(1, "Alpha", Some(31000001))]);
    let mut peer = FakePeer::connect(&network, &map_a, "fake").await;
    let first = peer.reader.read().await.unwrap();
    let PeerMsg::Online(entries) = first else {
        panic!("expected the online list first, got {first:?}");
    };
    assert_eq!(entries.len(), 1, "only itself");
    assert_eq!(entries[0].member, peer.target.public_key());
    let alpha = vec![pilot(1, "Alpha", Some(31000001))];
    assert_eq!(entries[0].snapshot.presence, Presence::Online(alpha));
    a.installation.shutdown().await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn unchanged_presence_is_sent_again_every_60_seconds_and_no_more_often() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a) = lone_member(&network, &dirs).await;
    map_a.set_presence(vec![pilot(1, "Alpha", Some(31000001))]);
    let mut peer = FakePeer::connect(&network, &map_a, "fake").await;
    let first = peer.next_presence().await.unwrap();
    let mut last = Instant::now();

    for _ in 0..3 {
        // Setting the same presence again changes nothing.
        map_a.set_presence(vec![pilot(1, "Alpha", Some(31000001))]);
        let early =
            tokio::time::timeout_at(last + Duration::from_millis(59_900), peer.next_presence())
                .await;
        assert!(early.is_err(), "sent again early: {early:?}");
        let again = tokio::time::timeout(Duration::from_millis(200), peer.next_presence())
            .await
            .expect("a heartbeat at 60 s")
            .unwrap();
        assert_eq!(again.characters, first.characters);
        assert!(again.seq > first.seq);
        last = Instant::now();
        // The peer's own heartbeat, or its session would time out.
        peer.send_presence(Vec::new()).await;
    }
    a.installation.shutdown().await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn changes_within_a_second_are_combined_into_one_snapshot() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a) = lone_member(&network, &dirs).await;
    let mut peer = FakePeer::connect(&network, &map_a, "fake").await;
    assert_eq!(pilots(&peer.next_presence().await.unwrap()), [] as [u64; 0]);
    let connected = Instant::now();

    for system in [31000002, 31000003, 31000004] {
        map_a.set_presence(vec![pilot(1, "Alpha", Some(system))]);
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let next = peer.next_presence().await.unwrap();
    assert!(connected.elapsed() >= Duration::from_secs(1));
    assert_eq!(next.characters, [pilot(1, "Alpha", Some(31000004))]);
    let none = tokio::time::timeout(Duration::from_secs(30), peer.next_presence()).await;
    assert!(none.is_err(), "only one snapshot for the burst: {none:?}");
    a.installation.shutdown().await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn switching_off_the_last_character_sends_an_empty_snapshot() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a) = lone_member(&network, &dirs).await;
    map_a.set_presence(vec![pilot(1, "Alpha", None)]);
    let mut peer = FakePeer::connect(&network, &map_a, "fake").await;
    assert_eq!(pilots(&peer.next_presence().await.unwrap()), [1]);

    map_a.set_presence(Vec::new());
    let next = peer.next_presence().await.unwrap();
    assert!(next.characters.is_empty() && !next.gone);
    a.installation.shutdown().await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn quitting_says_that_the_member_is_gone_before_closing() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a) = lone_member(&network, &dirs).await;
    map_a.set_presence(vec![pilot(1, "Alpha", Some(31000001))]);
    let mut peer = FakePeer::connect(&network, &map_a, "fake").await;
    assert_eq!(pilots(&peer.next_presence().await.unwrap()), [1]);

    a.installation.shutdown().await.unwrap();
    let last = peer.next_presence().await.expect("a goodbye");
    assert!(last.gone);
    assert!(
        peer.next_presence().await.is_none(),
        "then the stream closes"
    );
}

#[tokio::test(start_paused = true)]
async fn leaving_says_that_the_member_is_gone_before_closing() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a) = lone_member(&network, &dirs).await;
    map_a.set_presence(vec![pilot(1, "Alpha", Some(31000001))]);
    let mut peer = FakePeer::connect(&network, &map_a, "fake").await;
    assert_eq!(pilots(&peer.next_presence().await.unwrap()), [1]);

    a.installation.leave(map_a.map_id()).await.unwrap();
    let last = peer.next_presence().await.expect("a goodbye");
    assert!(last.gone);
    assert!(
        peer.next_presence().await.is_none(),
        "then the stream closes"
    );
    a.installation.shutdown().await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn a_member_that_quits_disappears_from_its_peers_at_once() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, b, map_b) = shared_map(&network, &dirs).await;
    map_a.set_presence(vec![pilot(1, "Alpha", Some(31000001))]);
    wait_seen(&map_b, 1, Some(Some(31000001))).await;

    let quit = Instant::now();
    a.installation.shutdown().await.unwrap();
    wait_seen(&map_b, 1, None).await;
    assert!(quit.elapsed() < Duration::from_secs(1));
    b.installation.shutdown().await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn presence_goes_stale_after_150_seconds_of_silence_and_is_removed_at_10_minutes() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a) = lone_member(&network, &dirs).await;
    let mut peer = FakePeer::connect(&network, &map_a, "fake").await;
    peer.send_presence(vec![pilot(7, "Gamma", Some(31000005))])
        .await;
    wait_seen(&map_a, 7, Some(Some(31000005))).await;
    let heard = Instant::now();
    let seen_entry = entry(&map_a, 7).unwrap();
    assert_eq!(seen_entry.peer, peer.addr);
    assert!(!seen_entry.stale);

    // A snapshot that isn't taken, so that the session outlives the
    // peer's presence.
    tokio::time::sleep_until(heard + Duration::from_secs(100)).await;
    peer.seq = 0;
    peer.send_presence(vec![pilot(7, "Gamma", Some(31000006))])
        .await;
    tokio::time::sleep_until(heard + Duration::from_secs(149)).await;
    assert!(!entry(&map_a, 7).unwrap().stale, "fresh at 149 s");
    tokio::time::sleep_until(heard + Duration::from_secs(151)).await;
    assert!(entry(&map_a, 7).unwrap().stale, "stale at 151 s");
    assert!(peer_is(&map_a, &peer.addr, Kind::Connected));

    tokio::time::sleep_until(heard + Duration::from_secs(599)).await;
    assert!(entry(&map_a, 7).is_some(), "still listed at 599 s");
    tokio::time::sleep_until(heard + Duration::from_secs(601)).await;
    assert!(entry(&map_a, 7).is_none(), "removed at 601 s");
    a.installation.shutdown().await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn presence_goes_stale_as_soon_as_the_connection_drops() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a) = lone_member(&network, &dirs).await;
    let mut peer = FakePeer::connect(&network, &map_a, "fake").await;
    peer.send_presence(vec![pilot(7, "Gamma", Some(31000005))])
        .await;
    wait_seen(&map_a, 7, Some(Some(31000005))).await;
    let heard = Instant::now();

    let addr = peer.addr.clone();
    let _ = peer.writer.shutdown().await;
    drop(peer);
    wait_for_peer(&map_a, &addr, Kind::Unreachable).await;
    let dropped = entry(&map_a, 7).expect("still listed");
    assert!(dropped.stale);
    assert!(heard.elapsed() < Duration::from_secs(1));

    tokio::time::sleep_until(heard + Duration::from_secs(599)).await;
    assert!(entry(&map_a, 7).is_some());
    tokio::time::sleep_until(heard + Duration::from_secs(601)).await;
    assert!(entry(&map_a, 7).is_none());
    a.installation.shutdown().await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn a_character_reported_by_two_peers_appears_once_from_the_newest_change() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a) = lone_member(&network, &dirs).await;
    let mut one = FakePeer::connect(&network, &map_a, "one").await;
    let mut two = FakePeer::connect(&network, &map_a, "two").await;

    one.send_presence(vec![
        pilot(7, "Gamma", Some(31000005)),
        pilot(8, "Delta", None),
    ])
    .await;
    wait_seen(&map_a, 7, Some(Some(31000005))).await;
    tokio::time::sleep(Duration::from_secs(2)).await;
    two.send_presence(vec![pilot(7, "Gamma", Some(31000006))])
        .await;
    wait_seen(&map_a, 7, Some(Some(31000006))).await;
    let view = map_a.presence().borrow().clone();
    let ids: Vec<u64> = view.iter().map(|p| p.character.character_id).collect();
    assert_eq!(ids, [7, 8]);
    assert_eq!(view[0].peer, two.addr);
    assert_eq!(view[1].peer, one.addr);

    tokio::time::sleep(Duration::from_secs(2)).await;
    one.send_presence(vec![
        pilot(7, "Gamma", Some(31000007)),
        pilot(8, "Delta", None),
    ])
    .await;
    wait_seen(&map_a, 7, Some(Some(31000007))).await;
    assert_eq!(entry(&map_a, 7).unwrap().peer, one.addr);
    assert_eq!(map_a.presence().borrow().len(), 2);
    a.installation.shutdown().await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn a_peer_repeating_itself_does_not_undo_another_peers_newer_change() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a) = lone_member(&network, &dirs).await;
    let mut laptop = FakePeer::connect(&network, &map_a, "laptop").await;
    let mut pc = FakePeer::connect(&network, &map_a, "pc").await;
    let old = pilot(7, "Gamma", Some(31000005));

    laptop.send_presence(vec![old.clone()]).await;
    wait_seen(&map_a, 7, Some(Some(31000005))).await;
    tokio::time::sleep(Duration::from_secs(2)).await;
    pc.send_presence(vec![pilot(7, "Gamma", Some(31000006))])
        .await;
    wait_seen(&map_a, 7, Some(Some(31000006))).await;
    tokio::time::sleep(Duration::from_secs(2)).await;

    // Delta shows that the laptop's repeat of Gamma has arrived.
    laptop
        .send_presence(vec![old, pilot(8, "Delta", None)])
        .await;
    wait_seen(&map_a, 8, Some(None)).await;
    let shown = entry(&map_a, 7).unwrap();
    assert_eq!(shown.character.system, Reported::Known(SystemId(31000006)));
    assert_eq!(shown.peer, pc.addr);

    tokio::time::sleep(Duration::from_secs(2)).await;
    laptop
        .send_presence(vec![pilot(7, "Gamma", Some(31000007))])
        .await;
    wait_seen(&map_a, 7, Some(Some(31000007))).await;
    assert_eq!(entry(&map_a, 7).unwrap().peer, laptop.addr);
    a.installation.shutdown().await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn a_character_stays_live_when_one_of_the_two_peers_reporting_it_disconnects() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a) = lone_member(&network, &dirs).await;
    let mut pc = FakePeer::connect(&network, &map_a, "pc").await;
    let mut laptop = FakePeer::connect(&network, &map_a, "laptop").await;

    pc.send_presence(vec![pilot(7, "Gamma", Some(31000005))])
        .await;
    wait_seen(&map_a, 7, Some(Some(31000005))).await;
    tokio::time::sleep(Duration::from_secs(2)).await;
    laptop
        .send_presence(vec![pilot(7, "Gamma", Some(31000006))])
        .await;
    wait_seen(&map_a, 7, Some(Some(31000006))).await;

    let laptop_addr = laptop.addr.clone();
    let _ = laptop.writer.shutdown().await;
    drop(laptop);
    wait_for_peer(&map_a, &laptop_addr, Kind::Unreachable).await;
    let shown = entry(&map_a, 7).unwrap();
    assert_eq!(shown.peer, pc.addr);
    assert!(!shown.stale);
    assert_eq!(shown.character.system, Reported::Known(SystemId(31000005)));

    // With both gone, it is stale.
    let pc_addr = pc.addr.clone();
    let _ = pc.writer.shutdown().await;
    drop(pc);
    wait_for_peer(&map_a, &pc_addr, Kind::Unreachable).await;
    assert!(entry(&map_a, 7).unwrap().stale);
    tokio::time::sleep(Duration::from_secs(601)).await;
    assert!(entry(&map_a, 7).is_none());
    a.installation.shutdown().await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn a_character_one_peer_reports_online_and_another_offline_is_online() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a) = lone_member(&network, &dirs).await;
    let mut one = FakePeer::connect(&network, &map_a, "one").await;
    let mut two = FakePeer::connect(&network, &map_a, "two").await;

    // Gamma's offline report arrives last, Delta's first. Epsilon shows
    // that a snapshot has arrived.
    one.send_presence(vec![
        pilot(7, "Gamma", Some(31000005)),
        pilot(8, "Delta", None),
    ])
    .await;
    wait_seen(&map_a, 7, Some(Some(31000005))).await;
    tokio::time::sleep(Duration::from_secs(2)).await;
    two.send_presence(vec![
        pilot(7, "Gamma", None),
        pilot(8, "Delta", Some(31000006)),
        pilot(9, "Epsilon", None),
    ])
    .await;
    wait_seen(&map_a, 9, Some(None)).await;

    let gamma = entry(&map_a, 7).unwrap();
    assert!(gamma.character.online);
    assert_eq!(gamma.peer, one.addr);
    let delta = entry(&map_a, 8).unwrap();
    assert!(delta.character.online);
    assert_eq!(delta.peer, two.addr);
    a.installation.shutdown().await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn an_oversized_online_list_closes_the_session() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a) = lone_member(&network, &dirs).await;
    let mut peer = FakePeer::connect(&network, &map_a, "fake").await;
    wait_for_peer(&map_a, &peer.addr, Kind::Connected).await;

    // An online list (type byte 1) of 33 KiB: over the 32 KiB cap.
    let len: u32 = 33 * 1024;
    let mut frame = len.to_be_bytes().to_vec();
    frame.push(1);
    frame.resize(4 + len as usize, 0);
    peer.writer.write_all(&frame).await.unwrap();
    wait_for_peer(&map_a, &peer.addr, Kind::Unreachable).await;
    while peer.next_presence().await.is_some() {}
    assert!(map_a.presence().borrow().is_empty());
    a.installation.shutdown().await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn a_flood_of_snapshots_is_dropped_after_a_small_burst() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a) = lone_member(&network, &dirs).await;
    let mut peer = FakePeer::connect(&network, &map_a, "fake").await;
    wait_for_peer(&map_a, &peer.addr, Kind::Connected).await;

    let burst = PRESENCE_BURST;
    for i in 0..20 {
        peer.send_presence(vec![pilot(7, "Gamma", Some(31000100 + i))])
            .await;
    }
    // Only the burst got through; the session stays up.
    wait_seen(&map_a, 7, Some(Some(31000100 + burst - 1))).await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(seen(&map_a, 7), Some(Some(31000100 + burst - 1)));
    assert!(peer_is(&map_a, &peer.addr, Kind::Connected));

    // At one a second, snapshots are taken again.
    for i in 0..3 {
        tokio::time::sleep(Duration::from_secs(1)).await;
        peer.send_presence(vec![pilot(7, "Gamma", Some(31000200 + i))])
            .await;
        wait_seen(&map_a, 7, Some(Some(31000200 + i))).await;
    }
    a.installation.shutdown().await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn snapshots_that_arrive_out_of_order_are_dropped() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a) = lone_member(&network, &dirs).await;
    let mut peer = FakePeer::connect(&network, &map_a, "fake").await;
    peer.seq = 10;
    peer.send_presence(vec![pilot(7, "Gamma", Some(31000005))])
        .await;
    wait_seen(&map_a, 7, Some(Some(31000005))).await;
    tokio::time::sleep(Duration::from_secs(2)).await;
    peer.seq = 5;
    peer.send_presence(vec![pilot(7, "Gamma", Some(31000006))])
        .await;
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert_eq!(seen(&map_a, 7), Some(Some(31000005)));
    a.installation.shutdown().await.unwrap();
}

/// Whether any file under `dir` contains `needle`.
fn any_file_contains(dir: &Path, needle: &[u8]) -> bool {
    std::fs::read_dir(dir).unwrap().any(|entry| {
        let path = entry.unwrap().path();
        if path.is_dir() {
            any_file_contains(&path, needle)
        } else {
            let bytes = std::fs::read(&path).unwrap_or_default();
            bytes.windows(needle.len()).any(|w| w == needle)
        }
    })
}

#[tokio::test(start_paused = true)]
async fn presence_never_reaches_the_map_or_the_disk() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, b, map_b) = shared_map(&network, &dirs).await;
    let mut status_b = map_b.status();
    let mut status_a = map_a.status();
    let heads = map_b.heads().await.unwrap();
    let mut alpha = pilot(1, "Qwertzuiop Presencename", Some(31000009));
    alpha.ship = Reported::Known(Ship {
        type_id: 11182,
        name: Some("Zxcvbnm Shipname".to_owned()),
    });
    map_a.set_presence(vec![alpha]);
    map_b.set_presence(vec![pilot(2, "Asdfghjkl Presencename", Some(31000008))]);
    wait_seen(&map_b, 1, Some(Some(31000009))).await;
    wait_seen(&map_a, 2, Some(Some(31000008))).await;

    assert_eq!(map_b.heads().await.unwrap(), heads);
    assert_eq!(systems(&map_a).await, [31000001]);
    assert_eq!(systems(&map_b).await, [31000001]);
    for status in [&mut status_a, &mut status_b] {
        while let Ok(event) = status.try_recv() {
            assert!(
                !matches!(event, Status::Changed { .. }),
                "presence changed the map: {event:?}"
            );
        }
    }

    a.installation.shutdown().await.unwrap();
    b.installation.shutdown().await.unwrap();
    for needle in ["Qwertzuiop", "Asdfghjkl", "Zxcvbnm"] {
        for node in ["a", "b"] {
            assert!(
                !any_file_contains(&dirs.path(node), needle.as_bytes()),
                "{needle} is on {node}'s disk"
            );
        }
    }
}

const HIDE_LOCATION_AND_SHIP_NAME: PresenceShown = PresenceShown {
    location: false,
    ship: ShipShown::WithoutName,
};

#[tokio::test(start_paused = true)]
async fn a_character_shows_everything_until_its_presence_shown_says_otherwise() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a) = lone_member(&network, &dirs).await;
    assert_eq!(map_a.presence_shown(1), PresenceShown::default());
    assert_eq!(
        PresenceShown::default(),
        PresenceShown {
            location: true,
            ship: ShipShown::WithName,
        }
    );
    map_a.set_presence(vec![pilot(1, "Alpha", Some(31000001))]);
    let mut peer = FakePeer::connect(&network, &map_a, "fake").await;
    let first = peer.next_presence().await.unwrap();
    assert_eq!(first.characters, [pilot(1, "Alpha", Some(31000001))]);
    a.installation.shutdown().await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn what_presence_shown_hides_is_never_sent() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a) = lone_member(&network, &dirs).await;
    map_a
        .set_presence_shown(1, HIDE_LOCATION_AND_SHIP_NAME)
        .await
        .unwrap();
    map_a
        .set_presence_shown(
            2,
            PresenceShown {
                location: true,
                ship: ShipShown::Hidden,
            },
        )
        .await
        .unwrap();
    map_a.set_presence(vec![
        pilot(1, "Alpha", Some(31000001)),
        pilot(2, "Bravo", Some(31000002)),
        // Offline: nothing to hide, and still shown offline.
        pilot(3, "Charlie", None),
    ]);
    let mut peer = FakePeer::connect(&network, &map_a, "fake").await;
    let first = peer.next_presence().await.unwrap();
    assert_eq!(
        first.characters,
        [
            CharacterPresence {
                character_id: 1,
                name: "Alpha".to_owned(),
                online: true,
                system: Reported::Hidden,
                ship: Reported::Known(Ship {
                    type_id: 11182,
                    name: None,
                }),
            },
            CharacterPresence {
                character_id: 2,
                name: "Bravo".to_owned(),
                online: true,
                system: Reported::Known(SystemId(31000002)),
                ship: Reported::Hidden,
            },
            pilot(3, "Charlie", None),
        ]
    );
    a.installation.shutdown().await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn a_change_to_presence_shown_reaches_peers_within_a_second() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, b, map_b) = shared_map(&network, &dirs).await;
    map_a.set_presence(vec![pilot(1, "Alpha", Some(31000009))]);
    wait_seen(&map_b, 1, Some(Some(31000009))).await;

    let changed = Instant::now();
    map_a
        .set_presence_shown(1, HIDE_LOCATION_AND_SHIP_NAME)
        .await
        .unwrap();
    let mut view = map_b.presence();
    tokio::time::timeout_at(
        changed + Duration::from_secs(1) + Duration::from_millis(1),
        view.wait_for(|v| {
            v.iter().any(|p| {
                p.character.character_id == 1
                    && p.character.system == Reported::Hidden
                    && p.character.ship.known().is_some_and(|s| s.name.is_none())
            })
        }),
    )
    .await
    .expect("hidden within a second")
    .unwrap();

    map_a
        .set_presence_shown(1, PresenceShown::default())
        .await
        .unwrap();
    wait_seen(&map_b, 1, Some(Some(31000009))).await;
    a.installation.shutdown().await.unwrap();
    b.installation.shutdown().await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn presence_shown_is_per_map_and_survives_switching_off_and_a_restart() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let a = Node::open(&network, &dirs, "a").await;
    let chain = a.installation.create_map(name("Chain")).await.unwrap();
    let home = a.installation.create_map(name("Home")).await.unwrap();
    chain.set_switch(1, true).await.unwrap();
    home.set_switch(1, true).await.unwrap();
    chain
        .set_presence_shown(1, HIDE_LOCATION_AND_SHIP_NAME)
        .await
        .unwrap();
    assert_eq!(home.presence_shown(1), PresenceShown::default());

    chain.set_switch(1, false).await.unwrap();
    chain.set_switch(1, true).await.unwrap();
    assert_eq!(chain.presence_shown(1), HIDE_LOCATION_AND_SHIP_NAME);

    let (chain_id, home_id) = (chain.map_id(), home.map_id());
    a.installation.shutdown().await.unwrap();
    let a = Node::open(&network, &dirs, "a").await;
    let chain = a.installation.member(chain_id).unwrap();
    let home = a.installation.member(home_id).unwrap();
    assert_eq!(chain.presence_shown(1), HIDE_LOCATION_AND_SHIP_NAME);
    assert_eq!(home.presence_shown(1), PresenceShown::default());
    a.installation.shutdown().await.unwrap();
}
