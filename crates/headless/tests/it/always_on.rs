//! The always-on member over the in-memory transport: a headless
//! installation, driven through its control socket while it runs, carries
//! edits between members who are never online together.
#![cfg(unix)]

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use polarized_core::System;
use polarized_headless::Config;
use polarized_headless::command::state_text;
use polarized_headless::control::{self, Request};
use polarized_headless::gate::Eve;
use polarized_net::{FrameReader, Listener, Membership, PeerMsg};
use polarized_releases::fake::FakeGitHub;
use polarized_runtime::{
    FeedTurns, Installation, Invite, MapName, Member, MemberError, MemoryNetwork, OnionAddr,
    PeerState, SystemId, Timestamp, Transport,
};
use polarized_zkillboard::Feed;
use polarized_zkillboard::fake::{FakeKill, FakeZkillboard};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::oneshot;
use tokio::task::JoinHandle;

use crate::common;

const PATIENCE: Duration = Duration::from_secs(20);

async fn eventually<F, Fut>(what: &str, mut check: F)
where
    F: FnMut() -> Fut,
    Fut: Future<Output = bool>,
{
    let start = std::time::Instant::now();
    while !check().await {
        assert!(start.elapsed() < PATIENCE, "timed out waiting for {what}");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

async fn systems(member: &Member) -> Vec<u32> {
    match member.state().await {
        Ok(state) => state.systems.keys().map(|s| s.0).collect(),
        Err(MemberError::Read(_)) => Vec::new(),
        Err(e) => panic!("{e}"),
    }
}

async fn add_system(member: &Member, id: u32) {
    member
        .put_system(System::new(SystemId(id), Timestamp(1)))
        .await
        .unwrap();
}

/// Joining `map`'s map, as an ungated one is joined: with no character.
async fn join(map: &Member) -> Request {
    Request::Join {
        invite: map.invite().await.unwrap().to_string(),
        character: None,
    }
}

/// A headless member running on `dir`, stopped through `stop`.
struct Headless {
    dir: PathBuf,
    stop: oneshot::Sender<()>,
    task: JoinHandle<Result<(), polarized_headless::RunError>>,
}

impl Headless {
    async fn start(network: &MemoryNetwork, dir: PathBuf) -> Self {
        Self::start_with(network, Config::new(dir, Eve::from_env())).await
    }

    async fn start_with(network: &MemoryNetwork, config: Config) -> Self {
        let dir = config.data_dir.clone();
        let (stop, stopped) = oneshot::channel::<()>();
        let task = tokio::spawn(polarized_headless::run(
            config,
            network.transport(),
            None,
            async move {
                let _ = stopped.await;
            },
        ));
        eventually("the control socket to answer", || async {
            control::send(&dir, &Request::List).await.is_ok()
        })
        .await;
        Self { dir, stop, task }
    }

    async fn ask(&self, request: Request) -> String {
        match control::send(&self.dir, &request).await.unwrap() {
            Ok(text) => text,
            Err(e) => panic!("{request:?} failed: {e:?}"),
        }
    }

    /// Stops it as SIGTERM would; returns how long that took.
    async fn stop(self) -> Duration {
        let start = std::time::Instant::now();
        self.stop.send(()).unwrap();
        self.task.await.unwrap().unwrap();
        start.elapsed()
    }
}

#[tokio::test]
async fn it_checks_for_new_versions_while_it_runs() {
    let tmp = tempfile::tempdir().unwrap();
    let github = FakeGitHub::start().await;
    github.publish("v99.0.0");
    let mut config = Config::new(tmp.path(), Eve::from_env());
    config.releases = Some(github.config("0.10.0"));
    let (stop, stopped) = oneshot::channel::<()>();
    let task = tokio::spawn(polarized_headless::run(
        config,
        MemoryNetwork::new().transport(),
        None,
        async move {
            let _ = stopped.await;
        },
    ));

    eventually("a check", || async { !github.requests().is_empty() }).await;

    stop.send(()).unwrap();
    task.await.unwrap().unwrap();
}

/// The peer of `member` other than `not`: the headless member's address,
/// as `member` saw it complete a handshake.
fn other_peer(member: &Member, not: Option<&OnionAddr>) -> OnionAddr {
    member
        .peers()
        .into_keys()
        .find(|p| Some(p) != not)
        .expect("a peer")
}

#[tokio::test(flavor = "multi_thread")]
async fn carries_edits_between_members_never_online_together() {
    let tmp = tempfile::tempdir().unwrap();
    let network = MemoryNetwork::new();

    // A makes the map and invites the box, which joins while running.
    let a = Installation::open(tmp.path().join("a"), network.transport())
        .await
        .unwrap();
    let map_a = a
        .create_map(MapName::new("Chain".into()).unwrap())
        .await
        .unwrap();
    add_system(&map_a, 31000001).await;
    let amarr = (SystemId(30002187), Timestamp(1));
    map_a.add_map_destination(amarr.0, amarr.1).await.unwrap();
    let map_id = map_a.map_id();
    let headless = Headless::start(&network, tmp.path().join("box")).await;
    headless.ask(join(&map_a).await).await;
    eventually("A and the box to sync", || async {
        map_a.peers().values().any(|p| p.synced_at.is_some())
    })
    .await;
    let box_addr = other_peer(&map_a, None);
    a.shutdown().await.unwrap();

    // B joins from the box's invite, gets A's system and map-wide
    // destination, adds a system, and leaves.
    let invite = headless.ask(Request::Invite("Chain".into())).await;
    let b = Installation::open(tmp.path().join("b"), network.transport())
        .await
        .unwrap();
    let map_b = b.join(invite.trim().parse().unwrap()).await.unwrap().member;
    eventually("B to get A's system", || async {
        systems(&map_b).await == [31000001]
    })
    .await;
    let destinations = map_b.state().await.unwrap().map_destinations;
    assert_eq!(Vec::from_iter(destinations), [amarr]);
    let mut status = map_b.status();
    add_system(&map_b, 31000002).await;
    common::synced_with(&map_b, &mut status, &box_addr).await;
    b.shutdown().await.unwrap();

    // A comes back and gets B's system from the box.
    let a = Installation::open(tmp.path().join("a"), network.transport())
        .await
        .unwrap();
    let map_a = a.member(map_id).unwrap();
    eventually("A to get B's system", || async {
        systems(&map_a).await == [31000001, 31000002]
    })
    .await;
    a.shutdown().await.unwrap();

    assert!(headless.stop().await < Duration::from_secs(6));
}

#[tokio::test(flavor = "multi_thread")]
async fn list_shows_each_map_with_its_peers_and_last_sync() {
    let tmp = tempfile::tempdir().unwrap();
    let network = MemoryNetwork::new();
    let a = Installation::open(tmp.path().join("a"), network.transport())
        .await
        .unwrap();
    let map_a = a
        .create_map(MapName::new("Home chain".into()).unwrap())
        .await
        .unwrap();
    add_system(&map_a, 31000001).await;
    let a_addr = map_a.invite().await.unwrap().addresses()[0].clone();
    let headless = Headless::start(&network, tmp.path().join("box")).await;
    headless.ask(join(&map_a).await).await;
    eventually("A and the box to sync", || async {
        map_a.peers().values().any(|p| p.synced_at.is_some())
    })
    .await;

    let list = headless.ask(Request::List).await;
    assert!(list.contains(&map_a.map_id().to_string()), "{list}");
    assert!(list.contains("Home chain"), "{list}");
    let epoch = map_a.epoch().unwrap();
    assert!(list.contains(&format!("epoch {}", epoch.seq)), "{list}");
    let peer_line = list
        .lines()
        .find(|l| l.contains(a_addr.as_str()))
        .unwrap_or_else(|| panic!("A's address in {list}"));
    assert!(peer_line.contains("connected"), "{list}");
    assert!(peer_line.contains("synced 20"), "{list}");
    assert!(list.contains("last sync 20"), "{list}");

    a.shutdown().await.unwrap();
    headless.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn invite_lists_the_box_first() {
    let tmp = tempfile::tempdir().unwrap();
    let network = MemoryNetwork::new();
    let a = Installation::open(tmp.path().join("a"), network.transport())
        .await
        .unwrap();
    let map_a = a
        .create_map(MapName::new("Chain".into()).unwrap())
        .await
        .unwrap();
    let headless = Headless::start(&network, tmp.path().join("box")).await;
    headless.ask(join(&map_a).await).await;
    eventually("A and the box to sync", || async {
        map_a.peers().values().any(|p| p.synced_at.is_some())
    })
    .await;
    let box_addr = other_peer(&map_a, None);

    // By ID this time.
    let invite: Invite = headless
        .ask(Request::Invite(map_a.map_id().to_string()))
        .await
        .trim()
        .parse()
        .unwrap();
    assert_eq!(invite.addresses()[0], box_addr);
    assert_eq!(invite.map_id(), map_a.map_id());

    a.shutdown().await.unwrap();
    headless.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_second_invite_reaches_a_member_that_is_online_without_a_restart() {
    let tmp = tempfile::tempdir().unwrap();
    let network = MemoryNetwork::new();
    let a = Installation::open(tmp.path().join("a"), network.transport())
        .await
        .unwrap();
    let map_a = a
        .create_map(MapName::new("Chain".into()).unwrap())
        .await
        .unwrap();
    let invite = map_a.invite().await.unwrap();
    let headless = Headless::start(&network, tmp.path().join("box")).await;
    let gone = Invite::new(
        invite.map_id(),
        invite.secret().clone(),
        invite.name().clone(),
        vec![MemoryNetwork::address_of("gone")],
    );
    let first = Request::Join {
        invite: gone.unwrap().to_string(),
        character: None,
    };
    headless.ask(first).await;

    let map_id = map_a.map_id();
    let said = headless.ask(join(&map_a).await).await;
    let added = format!("added 1 address to {map_id} (not arrived yet)\n");
    assert_eq!(said, added);
    eventually("A and the box to sync", || async {
        map_a.peers().values().any(|p| p.synced_at.is_some())
    })
    .await;
    // By now it has the map's name.
    let again = Request::Join {
        invite: invite.to_string(),
        character: None,
    };
    eventually("the box to have the map", || async {
        headless.ask(Request::List).await.contains("Chain")
    })
    .await;
    assert_eq!(
        headless.ask(again).await,
        format!(
            "you already had every address in this invite to {map_id} (Chain); trying them again\n"
        )
    );
    a.shutdown().await.unwrap();
    headless.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn leave_removes_the_map() {
    let tmp = tempfile::tempdir().unwrap();
    let network = MemoryNetwork::new();
    let a = Installation::open(tmp.path().join("a"), network.transport())
        .await
        .unwrap();
    let map_a = a
        .create_map(MapName::new("Chain".into()).unwrap())
        .await
        .unwrap();
    let headless = Headless::start(&network, tmp.path().join("box")).await;
    headless.ask(join(&map_a).await).await;
    headless
        .ask(Request::Leave(map_a.map_id().to_string()))
        .await;
    let list = headless.ask(Request::List).await;
    assert!(!list.contains(&map_a.map_id().to_string()), "{list}");
    assert!(!map_dir(&headless.dir, &map_a).exists());

    a.shutdown().await.unwrap();
    headless.stop().await;
}

fn map_dir(data: &Path, member: &Member) -> PathBuf {
    data.join("maps").join(member.map_id().to_string())
}

/// The kills `member` holds, and the highest number it was told of.
fn kills(member: &Member) -> (Vec<u64>, Option<u64>) {
    let kills = member.kills();
    let kills = kills.borrow();
    let mut ids: Vec<u64> = kills.iter().map(|kill| kill.id.0).collect();
    ids.sort();
    (ids, kills.heard_number())
}

/// `installation` reads `zkillboard`'s feed as the app would, in a time of
/// its own that goes faster, until it has read `number` for `map`.
async fn read_up_to(
    installation: &Installation,
    map: &Member,
    zkillboard: &FakeZkillboard,
    number: u64,
) {
    let turns = FeedTurns::new(Feed::new(zkillboard.config()));
    let mut at = SystemTime::now();
    // 5 minutes: enough for its turn to come, and to read.
    for _ in 0..300 {
        turns.step(installation, at).await;
        at += Duration::from_secs(1);
        if map.kills().borrow().number() == Some(number) {
            return;
        }
    }
    panic!("number {number} wasn't read");
}

/// Waits until the box, at `box_addr`, has `kills` and `number` to pass on,
/// so that `member` can leave. A peer driven by hand asks the box itself: it
/// connects as `nickname` and reads what it is sent. Kills go out after the
/// map's changes, so an edit that got there says nothing about them (#707).
async fn box_has(
    network: &MemoryNetwork,
    member: &Member,
    box_addr: &OnionAddr,
    nickname: &str,
    (kills, number): (&[u64], u64),
) {
    let invite = member.invite().await.unwrap();
    let me = Membership::new(
        invite.map_id(),
        invite.secret(),
        MemoryNetwork::address_of(nickname),
    );
    let sent_all = async {
        let transport = network.transport();
        let stream = transport.dial(invite.map_id(), box_addr).await.unwrap();
        let session = polarized_net::dial(stream, &me, box_addr, member.epoch())
            .await
            .unwrap();
        let mut reader = FrameReader::new(session.stream);
        let (mut sent, mut up_to) = (BTreeSet::new(), None);
        while !(kills.iter().all(|id| sent.contains(id)) && up_to == Some(number)) {
            if let PeerMsg::Kills(news) = reader.read().await.unwrap() {
                sent.extend(news.kills.iter().map(|kill| kill.id.0));
                up_to = up_to.max(news.number);
            }
        }
    };
    tokio::time::timeout(PATIENCE, sent_all)
        .await
        .expect("the box to pass the kills on");
}

/// With `box_feed`, the box may read that feed; without, it is as with
/// `--no-kill-feed`.
async fn carries_kills_between_members_never_online_together(box_feed: Option<&FakeZkillboard>) {
    let tmp = tempfile::tempdir().unwrap();
    let network = MemoryNetwork::new();
    let zkillboard = FakeZkillboard::start().await;

    // A reads a kill, passes it on to the box, and leaves.
    let a = Installation::open(tmp.path().join("a"), network.transport())
        .await
        .unwrap();
    let map_a = a
        .create_map(MapName::new("Chain".into()).unwrap())
        .await
        .unwrap();
    let map_id = map_a.map_id();
    let first = zkillboard.publish(FakeKill::new(1, 31000001, SystemTime::now()));
    read_up_to(&a, &map_a, &zkillboard, first).await;
    let mut config = Config::new(tmp.path().join("box"), Eve::from_env());
    config.zkillboard = box_feed.map(FakeZkillboard::config);
    let headless = Headless::start_with(&network, config).await;
    headless.ask(join(&map_a).await).await;
    eventually("A and the box to sync", || async {
        map_a.peers().values().any(|p| p.synced_at.is_some())
    })
    .await;
    let box_addr = other_peer(&map_a, None);
    box_has(&network, &map_a, &box_addr, "first", (&[1], first)).await;
    a.shutdown().await.unwrap();

    // B joins from the box's invite and gets it, and the number with it.
    // It reads the next one, and leaves.
    let invite = headless.ask(Request::Invite("Chain".into())).await;
    let b = Installation::open(tmp.path().join("b"), network.transport())
        .await
        .unwrap();
    let map_b = b.join(invite.trim().parse().unwrap()).await.unwrap().member;
    eventually("B to get A's kill", || async {
        kills(&map_b) == (vec![1], Some(first))
    })
    .await;
    let second = zkillboard.publish(FakeKill::new(2, 31000001, SystemTime::now()));
    read_up_to(&b, &map_b, &zkillboard, second).await;
    box_has(&network, &map_b, &box_addr, "second", (&[1, 2], second)).await;
    b.shutdown().await.unwrap();

    // A comes back, having forgotten its own, and gets both from the box.
    let a = Installation::open(tmp.path().join("a"), network.transport())
        .await
        .unwrap();
    let map_a = a.member(map_id).unwrap();
    eventually("A to get B's kill", || async {
        kills(&map_a) == (vec![1, 2], Some(second))
    })
    .await;
    if let Some(its_own) = box_feed {
        // It decides once a second whether to read. The others sent kills
        // less than 2 minutes ago, so it isn't its turn.
        tokio::time::sleep(Duration::from_millis(2500)).await;
        assert_eq!(its_own.requests(), []);
    }
    a.shutdown().await.unwrap();
    headless.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn without_the_feed_it_still_passes_kills_and_numbers_on() {
    carries_kills_between_members_never_online_together(None).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn it_passes_kills_on_and_waits_its_turn_to_read_like_any_member() {
    let its_own = FakeZkillboard::start().await;
    carries_kills_between_members_never_online_together(Some(&its_own)).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn it_reads_the_feed_when_it_is_its_turn_for_those_who_come_later() {
    let tmp = tempfile::tempdir().unwrap();
    let network = MemoryNetwork::new();
    let zkillboard = FakeZkillboard::start().await;
    let number = zkillboard.publish(FakeKill::new(1, 31000001, SystemTime::now()));
    // The box is alone in a map, so it needn't wait for anyone.
    let dir = tmp.path().join("box");
    let installation = Installation::open(&dir, network.transport()).await.unwrap();
    installation
        .create_map(MapName::new("Chain".into()).unwrap())
        .await
        .unwrap();
    installation.shutdown().await.unwrap();
    let mut config = Config::new(dir, Eve::from_env());
    config.zkillboard = Some(zkillboard.config());

    let headless = Headless::start_with(&network, config).await;
    eventually("the box to read past the kill", || async {
        let requests = zkillboard.requests();
        requests.iter().any(|r| r.number() == Some(number + 1))
    })
    .await;

    let invite = headless.ask(Request::Invite("Chain".into())).await;
    let b = Installation::open(tmp.path().join("b"), network.transport())
        .await
        .unwrap();
    let map_b = b.join(invite.trim().parse().unwrap()).await.unwrap().member;
    eventually("B to get the kill", || async {
        kills(&map_b) == (vec![1], Some(number))
    })
    .await;
    b.shutdown().await.unwrap();
    headless.stop().await;
}

#[test]
fn a_peer_only_others_are_connected_to_is_listed_as_online() {
    let text = state_text(&PeerState::OnlineIndirect);
    assert_eq!(text, "online, not directly connected");
}

/// Answers every member that dials `service` as an app that speaks only
/// `version` does.
async fn speak_only(mut service: Listener, version: u8) {
    while let Some(mut stream) = service.accept().await {
        let mut len = [0; 4];
        stream.read_exact(&mut len).await.unwrap();
        let mut hello = vec![0; u32::from_be_bytes(len) as usize];
        stream.read_exact(&mut hello).await.unwrap();
        // `Unsupported { min, max }`.
        let reply = [0, 0, 0, 3, 1, version, version];
        stream.write_all(&reply).await.unwrap();
        let _ = stream.read(&mut [0]).await;
    }
}

/// The anchor rule came with version 13 of ungated maps (#745).
#[tokio::test(flavor = "multi_thread")]
async fn it_and_a_peer_of_another_generation_refuse_each_other_and_list_says_who_is_older() {
    let tmp = tempfile::tempdir().unwrap();
    let network = MemoryNetwork::new();
    let a = Installation::open(tmp.path().join("a"), network.transport())
        .await
        .unwrap();
    let map_a = a
        .create_map(MapName::new("Chain".into()).unwrap())
        .await
        .unwrap();
    let map = map_a.map_id();
    let before = network.transport().listen(map, "before").await.unwrap();
    let after = network.transport().listen(map, "after").await.unwrap();
    let refused = [
        (
            before.onion_addr().clone(),
            "refused: it runs an older version of Polarized",
        ),
        (
            after.onion_addr().clone(),
            "refused: it runs a newer version of Polarized: update to sync with it",
        ),
    ];
    let peers = [
        tokio::spawn(speak_only(before, 10)),
        tokio::spawn(speak_only(after, 16)),
    ];

    // The box joins from an invite that lists them next to A.
    let from_a = map_a.invite().await.unwrap();
    let mut addresses = from_a.addresses().to_vec();
    addresses.extend(refused.iter().map(|(address, _)| address.clone()));
    let secret = from_a.secret().clone();
    let invite = Invite::new(map, secret, from_a.name().clone(), addresses).unwrap();
    let headless = Headless::start(&network, tmp.path().join("box")).await;
    let join = Request::Join {
        invite: invite.to_string(),
        character: None,
    };
    headless.ask(join).await;

    // It dials them, and says which side has to update.
    for (address, reason) in &refused {
        eventually(reason, || async {
            let list = headless.ask(Request::List).await;
            list.lines()
                .any(|line| line.contains(address.as_str()) && line.contains(reason))
        })
        .await;
    }

    // Dialed by the older one, it answers with the version that one needs.
    eventually("A and the box to sync", || async {
        map_a.peers().values().any(|p| p.synced_at.is_some())
    })
    .await;
    let box_addr = other_peer(&map_a, None);
    let mut stream = network.transport().dial(map, &box_addr).await.unwrap();
    stream.write_all(&[0, 0, 0, 2, 10, 0]).await.unwrap();
    let mut reply = Vec::new();
    let read = stream.read_to_end(&mut reply);
    tokio::time::timeout(PATIENCE, read).await.unwrap().unwrap();
    assert_eq!(reply, [0, 0, 0, 3, 1, 13, 13]);

    a.shutdown().await.unwrap();
    headless.stop().await;
    for peer in peers {
        peer.abort();
    }
}
