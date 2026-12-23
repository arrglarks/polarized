//! The always-on member over the in-memory transport: a headless
//! installation, driven through its control socket while it runs, carries
//! edits between members who are never online together.
#![cfg(unix)]

use std::path::{Path, PathBuf};
use std::time::Duration;

use polarized_core::System;
use polarized_headless::Config;
use polarized_headless::control::{self, Request};
use polarized_headless::gate::Eve;
use polarized_releases::fake::FakeGitHub;
use polarized_runtime::{
    Installation, MapName, Member, MemberError, MemoryNetwork, OnionAddr, Status, SystemId,
    Timestamp,
};
use tokio::sync::oneshot;
use tokio::task::JoinHandle;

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
        let (stop, stopped) = oneshot::channel::<()>();
        let task = tokio::spawn(polarized_headless::run(
            Config::new(dir.clone(), Eve::from_env()),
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
    let map_id = map_a.map_id();
    let headless = Headless::start(&network, tmp.path().join("box")).await;
    headless.ask(join(&map_a).await).await;
    eventually("A and the box to sync", || async {
        map_a.peers().values().any(|p| p.synced_at.is_some())
    })
    .await;
    let box_addr = other_peer(&map_a, None);
    a.shutdown().await.unwrap();

    // B joins from the box's invite, gets A's system, adds one, and leaves.
    let invite = headless.ask(Request::Invite("Chain".into())).await;
    let b = Installation::open(tmp.path().join("b"), network.transport())
        .await
        .unwrap();
    let map_b = b.join(invite.trim().parse().unwrap()).await.unwrap();
    eventually("B to get A's system", || async {
        systems(&map_b).await == [31000001]
    })
    .await;
    let mut status = map_b.status();
    add_system(&map_b, 31000002).await;
    tokio::time::timeout(PATIENCE, async {
        loop {
            if let Status::Synced { peer, .. } = status.recv().await.unwrap()
                && peer == box_addr
            {
                break;
            }
        }
    })
    .await
    .expect("B synced its edit with the box");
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
    let invite: polarized_runtime::Invite = headless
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
