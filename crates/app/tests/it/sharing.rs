//! Sharing a map (#54): Tor status, invites, joining, leaving, and the
//! peers' state in the `maps` and `active_map_peers` topics. Installations
//! share an in-memory network instead of Tor.

use std::path::Path;
use std::pin::pin;
use std::sync::Arc;
use std::time::{Duration, UNIX_EPOCH};

use crate::common::kill_world::released;
use crate::common::{FakeClipboard, Recorder, eventually, invite, offline_login, own_address};
use polarized_app::topic::{
    self, InvitePreview, MapEntry, Notice, PeerLine, PeerRefusal, PolicyIds, TorState, UiMapId,
    UtcMillis,
};
use polarized_app::{ErrorKind, INVITE_TIMEOUT, Network, OpenOptions, Shell, TorStatus};
use polarized_runtime::{AccessPolicy, Invite, MapName, MemoryNetwork, OnionAddr};
use tokio::sync::watch;

const J123555: u32 = 31000709;
const J105443: u32 = 31000007;

/// One installation on the test network, with Tor status under the test's
/// control.
async fn open(dir: &Path, network: &MemoryNetwork) -> (Shell<Recorder>, watch::Sender<TorStatus>) {
    let (tor, status) = watch::channel(TorStatus::Ready);
    let network = Network {
        transport: Arc::new(network.transport()),
        tor: status,
    };
    let options = OpenOptions {
        network,
        ..OpenOptions::default()
    };
    let shell = Shell::open_with(dir, Recorder::default(), offline_login(), options)
        .await
        .unwrap();
    (shell, tor)
}

#[tokio::test]
async fn the_installation_topic_shows_tor_status_as_it_changes() {
    let dir = tempfile::tempdir().unwrap();
    let network = MemoryNetwork::new();
    let (shell, tor) = open(dir.path(), &network).await;
    assert_eq!(shell.get_installation().tor, TorState::Ready);

    tor.send_replace(TorStatus::Bootstrapping { percent: 40 });
    eventually("bootstrapping to be pushed", || async {
        (shell.sink().last::<topic::Installation>()?.tor == TorState::Bootstrapping { percent: 40 })
            .then_some(())
    })
    .await;
    assert_eq!(
        shell.get_installation().tor,
        TorState::Bootstrapping { percent: 40 }
    );

    let retrying_at = UNIX_EPOCH + Duration::from_secs(1_800_000_000);
    tor.send_replace(TorStatus::Failed { retrying_at });
    eventually("the failure to be pushed", || async {
        (shell.sink().last::<topic::Installation>()?.tor
            == TorState::Failed {
                retrying_at: UtcMillis(1_800_000_000_000),
            })
        .then_some(())
    })
    .await;
}

/// How often the fake clipboard is read.
const FAST: Duration = Duration::from_millis(10);

fn entry(shell: &Shell<Recorder>, id: &UiMapId) -> Option<MapEntry> {
    shell.get_maps().maps.into_iter().find(|m| &m.map_id == id)
}

async fn homes(shell: &Shell<Recorder>) -> Option<Vec<u32>> {
    let view = shell.get_active_map_view().await.ok()?;
    Some(view.map?.homes)
}

/// A creates a map with home J123555 and copies an invite to it.
async fn create_and_invite(a: &Shell<Recorder>) -> (UiMapId, String) {
    let map = a.create_map("Chain".into()).await.unwrap();
    a.add_home(map.clone(), J123555).await.unwrap();
    let invite = invite(a, &map).await;
    (map, invite)
}

#[tokio::test]
async fn an_invite_copied_in_one_installation_joins_the_map_in_another_and_edits_flow_both_ways() {
    let dir = tempfile::tempdir().unwrap();
    let network = MemoryNetwork::new();
    let (a, _tor_a) = open(&dir.path().join("a"), &network).await;
    let (map, invite) = create_and_invite(&a).await;
    assert!(invite.starts_with("polarized:"), "{invite}");

    let (b, _tor_b) = open(&dir.path().join("b"), &network).await;
    assert_eq!(b.join_map(invite).await.unwrap(), map);
    let joined = entry(&b, &map).unwrap();
    assert_eq!((joined.name.as_str(), joined.active), ("Chain", true));
    assert_eq!(b.get_installation().active_map, Some(map.clone()));

    eventually("B to hold A's map", || async {
        let arrived = entry(&b, &map)?.arrived;
        (arrived && homes(&b).await? == vec![J123555]).then_some(())
    })
    .await;

    b.add_home(map.clone(), J105443).await.unwrap();
    eventually("A to see B's edit", || async {
        (homes(&a).await?.len() == 2).then_some(())
    })
    .await;

    // Both see each other connected and synced.
    for shell in [&a, &b] {
        let synced = eventually("the peers to settle", || async {
            let e = entry(shell, &map)?;
            (e.reachable_peers == 1 && e.last_synced_at.is_some()).then_some(e)
        })
        .await;
        assert_eq!(synced.known_peers, 1);
        assert_eq!(synced.refusal, None);
        let peers = shell.get_active_map_peers();
        assert_eq!(peers.map_id, Some(map.clone()));
        assert_eq!(peers.peers.len(), 1);
        let peer = &peers.peers[0];
        assert_eq!(peer.state, PeerLine::Connected);
        assert!(peer.address.ends_with(".onion"));
        assert!(
            peer.address
                .starts_with(peer.short_address.trim_end_matches('…'))
        );
        assert!(peer.short_address.len() < peer.address.len());
    }
    assert!(
        b.sink().last::<topic::ActiveMapPeers>().is_some(),
        "peer changes are pushed"
    );
}

#[tokio::test]
async fn a_joined_map_waits_for_its_first_sync_and_cant_be_edited_until_then() {
    let dir = tempfile::tempdir().unwrap();
    let network = MemoryNetwork::new();
    let (a, _tor_a) = open(&dir.path().join("a"), &network).await;
    let (map, invite) = create_and_invite(&a).await;
    a.shutdown().await; // Nobody is online to sync with.

    let (b, _tor_b) = open(&dir.path().join("b"), &network).await;
    let clipboard = FakeClipboard::default();
    b.watch_clipboard_every(clipboard.clone(), FAST);
    b.join_map(invite).await.unwrap();
    let waiting = entry(&b, &map).unwrap();
    assert_eq!(waiting.name, "Chain", "named from the invite");
    assert!(!waiting.arrived);
    assert_eq!(b.get_active_map_view().await.unwrap().map, None);
    let edit = b.add_home(map.clone(), J123555).await.unwrap_err();
    assert_eq!(edit.kind, ErrorKind::Map);
    let copy = b.copy_invite(map.clone()).await.unwrap_err();
    assert_eq!(copy.kind, ErrorKind::Map);
    assert!(copy.message.contains("hasn't arrived"), "{}", copy.message);
    let peers = b.get_active_map_peers().peers;
    assert_eq!(peers.len(), 1, "the invite's address is a known peer");
    eventually("A to be unreachable", || async {
        matches!(
            b.get_active_map_peers().peers[0].state,
            PeerLine::Unreachable { .. }
        )
        .then_some(())
    })
    .await;

    // After a restart the invite's name is gone, but the map still waits.
    b.shutdown().await;
    drop(b);
    let (b, _tor_b) = open(&dir.path().join("b"), &network).await;
    let waiting = entry(&b, &map).unwrap();
    assert!(!waiting.arrived);
    assert!(waiting.name.starts_with("Joined map "), "{}", waiting.name);
    assert_eq!(b.get_active_map_view().await.unwrap().map, None);
}

#[tokio::test]
async fn the_join_dialog_rejects_what_isnt_an_invite_with_a_reason() {
    let dir = tempfile::tempdir().unwrap();
    let network = MemoryNetwork::new();
    let (b, _tor) = open(dir.path(), &network).await;
    for text in ["hello", "polarized:abcdefgh", ""] {
        let e = b.join_map(text.into()).await.unwrap_err();
        assert_eq!(e.kind, ErrorKind::InvalidArgument, "{text:?}");
        assert!(
            e.message.starts_with("this isn't a usable invite: "),
            "{}",
            e.message
        );
    }
    assert!(b.get_maps().maps.is_empty());
}

/// `invite` as someone else would send it: with another name for the map, and
/// the addresses of the members `nicknames`.
fn listing(invite: &str, nicknames: &[&str]) -> Invite {
    let invite: Invite = invite.parse().unwrap();
    let addresses = nicknames.iter().map(|n| MemoryNetwork::address_of(n));
    let name = MapName::new("Another name".into()).unwrap();
    let (id, secret) = (invite.map_id(), invite.secret().clone());
    Invite::new(id, secret, name, addresses.collect()).unwrap()
}

/// The last notice of the addresses added to `map`, called `name`.
fn added(shell: &Shell<Recorder>, map: &UiMapId, name: &str) -> Option<u32> {
    let Notice::AddressesAdded {
        map_id,
        name: called,
        added,
    } = shell.sink().last::<Notice>()?
    else {
        return None;
    };
    assert_eq!((&map_id, called.as_str()), (map, name));
    Some(added)
}

#[tokio::test]
async fn a_second_invite_adds_its_addresses_and_makes_the_map_active() {
    let dir = tempfile::tempdir().unwrap();
    let network = MemoryNetwork::new();
    let (a, _tor) = open(dir.path(), &network).await;
    let (map, invite) = create_and_invite(&a).await;
    let other = a.create_map("Other".into()).await.unwrap();
    let second = listing(&invite, &["one", "two", "three"]).to_string();

    let preview = a.preview_invite(second.clone()).await.unwrap();
    let expected = InvitePreview {
        name: "Chain".into(),
        already_in: true,
        gate: None,
    };
    assert_eq!(preview, expected);
    assert_eq!(a.get_installation().active_map, Some(other));

    assert_eq!(a.join_map(second.clone()).await.unwrap(), map);
    assert_eq!(added(&a, &map, "Chain"), Some(3));
    assert_eq!(a.get_installation().active_map, Some(map.clone()));
    let pushed = a.sink().last::<topic::Installation>().unwrap();
    assert_eq!(pushed.active_map, Some(map.clone()));
    let chain = entry(&a, &map).unwrap();
    assert_eq!((chain.name.as_str(), chain.arrived), ("Chain", true));
    assert_eq!(chain.known_peers, 3);
    assert_eq!(a.sink().last::<topic::Maps>().unwrap(), a.get_maps());
    let peers = a.sink().last::<topic::ActiveMapPeers>().unwrap();
    assert_eq!(peers.peers.len(), 3);
    assert_eq!(homes(&a).await, Some(vec![J123555]));
    a.add_home(map.clone(), J105443).await.unwrap();

    a.join_map(second).await.unwrap();
    assert_eq!(added(&a, &map, "Chain"), Some(0));
}

#[tokio::test]
async fn a_second_invite_to_a_map_that_has_not_arrived_keeps_what_it_is_called_here() {
    let dir = tempfile::tempdir().unwrap();
    let network = MemoryNetwork::new();
    let (a, _tor_a) = open(&dir.path().join("a"), &network).await;
    let (map, invite) = create_and_invite(&a).await;
    let b_dir = dir.path().join("b");
    let (b, _tor_b) = open(&b_dir, &network).await;
    let gone = listing(&invite, &["gone"]).to_string();
    b.join_map(gone).await.unwrap();
    b.shutdown().await;
    drop(b);
    released(&b_dir).await;
    let (b, _tor_b) = open(&b_dir, &network).await;
    let name = entry(&b, &map).unwrap().name;
    assert!(name.starts_with("Joined map "), "{name}");

    let second = listing(&invite, &["also gone"]).to_string();
    assert_eq!(b.preview_invite(second.clone()).await.unwrap().name, name);
    b.join_map(second).await.unwrap();
    assert_eq!(added(&b, &map, &name), Some(1));
    let waiting = entry(&b, &map).unwrap();
    assert_eq!((waiting.name, waiting.arrived), (name.clone(), false));

    // It arrives once an invite lists a member who is online.
    b.join_map(invite).await.unwrap();
    assert_eq!(added(&b, &map, &name), Some(1));
    eventually("B to hold A's map", || async {
        let entry = entry(&b, &map)?;
        (entry.arrived && entry.name == "Chain").then_some(())
    })
    .await;
}

#[tokio::test]
async fn an_invite_that_does_not_match_the_map_is_refused_with_the_reason() {
    let dir = tempfile::tempdir().unwrap();
    let network = MemoryNetwork::new();
    let (a, _tor) = open(dir.path(), &network).await;
    let (map, invite) = create_and_invite(&a).await;
    let policy = AccessPolicy::new(vec![109299958], vec![]).unwrap();
    let gated = listing(&invite, &["one"]).with_policy(policy).to_string();

    let previewed = a.preview_invite(gated.clone()).await.unwrap_err();
    let joined = a.join_map(gated).await.unwrap_err();
    for e in [previewed, joined] {
        assert_eq!(e.kind, ErrorKind::InvalidArgument);
        assert!(e.message.contains("doesn't match"), "{}", e.message);
    }
    assert_eq!(entry(&a, &map).unwrap().known_peers, 0);
    assert_eq!(added(&a, &map, "Chain"), None);
}

#[tokio::test]
async fn copying_an_invite_gives_up_when_the_maps_service_never_comes_up() {
    let dir = tempfile::tempdir().unwrap();
    // No network: the service never comes up.
    let shell = Shell::open(dir.path(), Recorder::default(), offline_login())
        .await
        .unwrap();
    shell.watch_clipboard_every(FakeClipboard::default(), FAST);
    let map = shell.create_map("Chain".into()).await.unwrap();
    tokio::time::pause();
    let started = tokio::time::Instant::now();
    let e = shell.copy_invite(map).await.unwrap_err();
    assert_eq!(e.kind, ErrorKind::Network);
    assert!(e.message.contains("try again"), "{}", e.message);
    assert!(started.elapsed() >= INVITE_TIMEOUT);
    assert_eq!(
        shell.get_installation().tor,
        TorState::Bootstrapping { percent: 0 }
    );
}

/// Asks for an invite to `map`, whose service is up, while the disk is busy
/// for longer than [`INVITE_TIMEOUT`].
async fn copies_an_invite_once_the_disk_is_done(shell: &Shell<Recorder>, map: &UiMapId) {
    let expected = invite(shell, map).await;
    let clipboard = FakeClipboard::default();
    shell.watch_clipboard_every(clipboard.clone(), FAST);
    let stall = shell.stall_map_files(map).await;

    tokio::time::pause();
    let mut copying = pin!(shell.copy_invite(map.clone()));
    tokio::select! {
        // Asks for the invite first, so its time has begun to run.
        biased;
        copied = &mut copying => panic!("the disk is still busy: {copied:?}"),
        () = pass(INVITE_TIMEOUT * 2) => {}
    }
    tokio::time::resume();
    assert_eq!(clipboard.text(), None);

    drop(stall);
    copying.await.unwrap();
    assert_eq!(clipboard.text(), Some(expected));
}

/// Lets `time` pass, and everything that waited for it run. Simulated time
/// doesn't pass by itself while a map's files are stalled.
async fn pass(time: Duration) {
    tokio::time::advance(time).await;
    for _ in 0..100 {
        tokio::task::yield_now().await;
    }
}

#[tokio::test]
async fn a_busy_disk_delays_an_invite_but_does_not_refuse_it() {
    let dir = tempfile::tempdir().unwrap();
    let (shell, _tor) = open(dir.path(), &MemoryNetwork::new()).await;
    let map = shell.create_map("Chain".into()).await.unwrap();
    copies_an_invite_once_the_disk_is_done(&shell, &map).await;
}

#[tokio::test]
async fn a_busy_disk_delays_an_invite_to_a_gated_map_but_does_not_refuse_it() {
    let dir = tempfile::tempdir().unwrap();
    let (shell, _tor) = open(dir.path(), &MemoryNetwork::new()).await;
    let policy = PolicyIds {
        corp_ids: vec![109299958],
        alliance_ids: vec![],
    };
    let map = shell
        .create_gated_map("Chain".into(), policy)
        .await
        .unwrap();
    copies_an_invite_once_the_disk_is_done(&shell, &map).await;
}

#[tokio::test]
async fn copying_an_invite_without_a_clipboard_fails_clearly() {
    let dir = tempfile::tempdir().unwrap();
    let network = MemoryNetwork::new();
    let (a, _tor) = open(dir.path(), &network).await;
    let map = a.create_map("Chain".into()).await.unwrap();
    let e = a.copy_invite(map).await.unwrap_err();
    assert_eq!(e.kind, ErrorKind::Clipboard);
}

#[tokio::test]
async fn leaving_a_map_removes_it_and_another_map_becomes_active() {
    let dir = tempfile::tempdir().unwrap();
    let network = MemoryNetwork::new();
    let (a, _tor_a) = open(&dir.path().join("a"), &network).await;
    let (map, invite) = create_and_invite(&a).await;
    let (b, _tor_b) = open(&dir.path().join("b"), &network).await;
    let own = b.create_map("Own".into()).await.unwrap();
    b.join_map(invite).await.unwrap();
    eventually("B to hold A's map", || async {
        entry(&b, &map)?.arrived.then_some(())
    })
    .await;

    b.leave_map(map.clone()).await.unwrap();
    let maps = b.get_maps().maps;
    assert_eq!(maps.len(), 1);
    assert_eq!((&maps[0].map_id, maps[0].active), (&own, true));
    assert_eq!(b.get_installation().active_map, Some(own.clone()));
    assert_eq!(b.sink().last::<topic::Maps>().unwrap().maps, maps);
    assert_eq!(b.get_active_map_peers().map_id, Some(own.clone()));
    assert_eq!(
        b.get_active_map_view().await.unwrap().map.unwrap().map_id,
        own
    );
    let again = b.leave_map(map.clone()).await.unwrap_err();
    assert_eq!(again.kind, ErrorKind::UnknownMap);

    // A only finds B unreachable.
    eventually("A to find B gone", || async {
        let peers = a.get_active_map_peers().peers;
        matches!(peers.first()?.state, PeerLine::Unreachable { .. }).then_some(())
    })
    .await;
    assert_eq!(entry(&a, &map).unwrap().reachable_peers, 0);

    // Leaving the last map leaves no active map.
    b.leave_map(own).await.unwrap();
    assert!(b.get_maps().maps.is_empty());
    assert_eq!(b.get_installation().active_map, None);
    assert_eq!(b.get_active_map_view().await.unwrap().map, None);

    // And it stays gone after a restart.
    b.shutdown().await;
    drop(b);
    let (b, _tor_b) = open(&dir.path().join("b"), &network).await;
    assert!(b.get_maps().maps.is_empty());
}

#[tokio::test]
async fn a_map_left_and_joined_again_shows_no_earlier_preview_or_prompt() {
    let dir = tempfile::tempdir().unwrap();
    let network = MemoryNetwork::new();
    let (a, _tor_a) = open(&dir.path().join("a"), &network).await;
    let (map, invite) = create_and_invite(&a).await;
    a.connect(map.clone(), J123555, J105443).await.unwrap();
    // On the map before B joins, so it is there again when B rejoins.
    let scan = "ABC-123\tCosmic Signature\tWormhole\tUnstable Wormhole\t100.0%\t4.21 AU\n";
    a.paste_scan(map.clone(), Some(J123555), scan.into())
        .await
        .unwrap();
    let (b, _tor_b) = open(&dir.path().join("b"), &network).await;
    let arrived = || async {
        let view = b.get_active_map_view().await.ok()?.map?;
        (view.connections.len() == 1).then_some(view)
    };
    b.join_map(invite.clone()).await.unwrap();
    eventually("B to hold A's map", arrived).await;
    b.paste_scan(map.clone(), Some(J123555), scan.into())
        .await
        .unwrap();
    let link = format!("{J105443}:{J123555}");
    b.preview_connection_removal(map.clone(), link, None)
        .await
        .unwrap();
    let before = b.get_active_map_view().await.unwrap().map.unwrap();
    assert!(before.removal.is_some());
    assert_eq!(before.prompts.len(), 1);

    b.leave_map(map.clone()).await.unwrap();
    b.join_map(invite).await.unwrap();

    let again = eventually("B to hold A's map again", arrived).await;
    assert_eq!((again.removal, again.prompts), (None, vec![]));
}

#[tokio::test]
async fn a_peer_that_refuses_shows_why_in_both_topics() {
    let dir = tempfile::tempdir().unwrap();
    let network = MemoryNetwork::new();
    let (a, _tor_a) = open(&dir.path().join("a"), &network).await;
    let (map, invite) = create_and_invite(&a).await;
    // The right map and address, the wrong secret.
    let real: Invite = invite.parse().unwrap();
    let forged = Invite::new(
        real.map_id(),
        polarized_net::MapSecret([7; 32]),
        MapName::new("Chain".into()).unwrap(),
        real.addresses().to_vec(),
    )
    .unwrap();

    let (b, _tor_b) = open(&dir.path().join("b"), &network).await;
    b.join_map(forged.to_string()).await.unwrap();
    let refusal = eventually("B to report the refusal", || async {
        entry(&b, &map)?.refusal
    })
    .await;
    assert_eq!(refusal, PeerRefusal::NotAMember);
    assert_eq!(
        b.get_active_map_peers().peers[0].state,
        PeerLine::Refused {
            reason: PeerRefusal::NotAMember
        }
    );
}

#[tokio::test]
async fn a_known_peer_only_others_are_connected_to_is_shown_as_online_not_directly_connected() {
    let dir = tempfile::tempdir().unwrap();
    let network = MemoryNetwork::new();
    let (a, _tor_a) = open(&dir.path().join("a"), &network).await;
    let (map, invite) = create_and_invite(&a).await;
    let mut shells = Vec::new();
    for name in ["b", "c"] {
        let (shell, tor) = open(&dir.path().join(name), &network).await;
        shell.join_map(invite.clone()).await.unwrap();
        shells.push((shell, tor));
    }
    // The invite lists only A.
    let mut addresses = Vec::new();
    for (shell, _) in &shells {
        eventually("everyone to connect", || async {
            let e = entry(shell, &map)?;
            (e.arrived && e.reachable_peers == 2).then_some(())
        })
        .await;
        addresses.push(own_address(shell, &map).await);
    }
    for (shell, _) in shells.drain(..) {
        shell.shutdown().await;
    }
    for name in ["b", "c"] {
        released(&dir.path().join(name)).await;
    }

    network.keep_apart(&addresses[0], &addresses[1]);
    for name in ["b", "c"] {
        shells.push(open(&dir.path().join(name), &network).await);
    }
    let (b, _) = &shells[0];
    eventually("C to be listed as online", || async {
        let peers = b.get_active_map_peers().peers;
        let line = |addr: &OnionAddr| peers.iter().find(|p| p.address == addr.as_str());
        (line(&addresses[1])?.state == PeerLine::OnlineIndirect).then_some(())
    })
    .await;
    assert_eq!(entry(b, &map).unwrap().reachable_peers, 2);
}
