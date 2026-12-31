//! The always-on member on gated maps (ADR 0001's amendment, ADR 0014):
//! a gate character logged in on the box, over the in-memory transport and
//! a fake EVE SSO and ESI, between app-style installations (opened with the
//! same shared gate services the app uses).
#![cfg(unix)]

use std::path::{Path, PathBuf};
use std::pin::pin;
use std::sync::Arc;
use std::time::Duration;

use polarized_core::System;
use polarized_esi::fake::{FakeSso, MemoryKeychain};
use polarized_esi::{Characters, Keychain, Poller};
use polarized_gate::EsiGate;
use polarized_headless::command::{self, INVITE_TIMEOUT, Mode};
use polarized_headless::control::{self, Request};
use polarized_headless::gate::{self, Eve};
use polarized_headless::{CommandError, ErrorKind};
use polarized_headless::{Config, client, login};
use polarized_runtime::{
    AccessPolicy, Character, GateReason, Installation, MapName, Member, MemberError, MemoryNetwork,
    Offline, OnionAddr, RecheckTiming, RefusalReason, Status, SystemId, Timestamp,
};
use tokio::sync::{broadcast, mpsc, oneshot};
use tokio::task::JoinHandle;

use crate::common;

const ARR: u64 = 2112625428;
const BEE: u64 = 2112000001;
const KEEPER: u64 = 2112000003;
const SCOUT: u64 = 2112000002;

const CORP: u32 = 109299958;
const OTHER_CORP: u32 = 98388312;

const PATIENCE: Duration = Duration::from_secs(20);

async fn eventually<F, Fut>(what: &str, mut check: F)
where
    F: FnMut() -> Fut,
    Fut: Future<Output = bool>,
{
    let start = std::time::Instant::now();
    while !check().await {
        assert!(start.elapsed() < PATIENCE, "timed out waiting for {what}");
        tokio::time::sleep(Duration::from_millis(20)).await;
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

struct Setup {
    sso: FakeSso,
    network: MemoryNetwork,
    tmp: tempfile::TempDir,
}

impl Setup {
    async fn new() -> Self {
        let sso = FakeSso::start().await;
        for character in [ARR, BEE, KEEPER] {
            sso.set_affiliation(character, CORP, None);
        }
        sso.set_affiliation(SCOUT, OTHER_CORP, None);
        Self {
            sso,
            network: MemoryNetwork::new(),
            tmp: tempfile::tempdir().unwrap(),
        }
    }

    fn config(&self, dir: &Path) -> Config {
        Config::new(dir, self.eve())
    }

    fn eve(&self) -> Eve {
        Eve {
            sso: self.sso.config(),
            esi: self.sso.esi_config(),
        }
    }

    fn dir(&self, name: &str) -> PathBuf {
        self.tmp.path().join(name)
    }

    /// An app-style installation in `name`: the shared gate services over
    /// its characters, as the app wires them.
    async fn app(&self, name: &str, keychain: &Arc<MemoryKeychain>) -> App {
        self.app_rechecking(name, keychain, RecheckTiming::Standard)
            .await
    }

    /// An app-style installation re-checking its gated maps' characters as
    /// `timing` says.
    async fn app_rechecking(
        &self,
        name: &str,
        keychain: &Arc<MemoryKeychain>,
        timing: RecheckTiming,
    ) -> App {
        let poller = Arc::new(Poller::new(self.sso.esi_config()));
        let (services, slot) = EsiGate::new(&self.sso.config(), poller, timing);
        let installation =
            Installation::open_with_gate(self.dir(name), self.network.transport(), services)
                .await
                .unwrap();
        let characters = slot.fill(
            self.sso.config(),
            keychain.clone(),
            Arc::new(self.sso.browser()),
            &installation,
        );
        App {
            installation,
            characters,
        }
    }

    /// Logs `character` in on an app, and lists it in the installation as the app does, so the app opened
    /// there again knows it from the start.
    async fn log_in(&self, app: &App, character: u64, name: &str) {
        self.sso.will_log_in(character, name);
        app.characters.login().await.unwrap();
        let listed = Character {
            id: character,
            name: name.to_owned(),
        };
        app.installation
            .update_characters(move |list| list.push(listed))
            .await
            .unwrap();
    }

    /// A makes a gated map for CORP with ARR switched on.
    async fn gated_map(&self, a: &App) -> Member {
        self.log_in(a, ARR, "Arr Glarks").await;
        let map = a
            .installation
            .create_gated_map_for(
                MapName::new("Night Ops".into()).unwrap(),
                AccessPolicy::new(vec![CORP], vec![]).unwrap(),
                &[ARR],
            )
            .await
            .unwrap();
        add_system(&map, 31000001).await;
        map
    }

    /// Logs `character` in on the box at `dir` with `polarized-headless
    /// login`, its redirect reaching the box's listener.
    async fn box_login(&self, dir: &Path, character: u64, name: &str) -> String {
        self.sso.will_log_in(character, name);
        let (_paste, pasted) = mpsc::channel(1);
        login::login(&self.config(dir), Arc::new(self.sso.browser()), pasted)
            .await
            .unwrap()
    }
}

struct App {
    installation: Installation,
    characters: Arc<Characters>,
}

/// A headless member running on `dir`, stopped through `stop`.
struct Headless {
    dir: PathBuf,
    stop: oneshot::Sender<()>,
    task: JoinHandle<Result<(), polarized_headless::RunError>>,
}

impl Headless {
    async fn start(setup: &Setup, dir: PathBuf) -> Self {
        Self::start_rechecking(setup, dir, RecheckTiming::Standard).await
    }

    /// A headless member re-checking its gated maps' characters as
    /// `timing` says.
    async fn start_rechecking(setup: &Setup, dir: PathBuf, timing: RecheckTiming) -> Self {
        let (stop, stopped) = oneshot::channel::<()>();
        let mut config = setup.config(&dir);
        config.recheck = timing;
        let task = tokio::spawn(polarized_headless::run(
            config,
            setup.network.transport(),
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

    async fn try_ask(&self, request: Request) -> Result<String, CommandError> {
        control::send(&self.dir, &request).await.unwrap()
    }

    async fn ask(&self, request: Request) -> String {
        match self.try_ask(request.clone()).await {
            Ok(text) => text,
            Err(e) => panic!("{request:?} failed: {e:?}"),
        }
    }

    async fn join(&self, map: &Member, character: &str) -> String {
        self.ask(Request::Join {
            invite: map.invite().await.unwrap().to_string(),
            character: Some(character.to_owned()),
        })
        .await
    }

    async fn stop(self) {
        self.stop.send(()).unwrap();
        self.task.await.unwrap().unwrap();
    }
}

fn the_peer(member: &Member) -> OnionAddr {
    member.peers().into_keys().next().expect("a peer")
}

/// Waits for the member whose `status` this is to drop `peer` for
/// `reason`. Subscribe before whatever drops it: a peer dropped as not
/// admitted is forgotten at once, so its refused state may last too short
/// a time to be polled.
async fn dropped(status: &mut broadcast::Receiver<Status>, peer: &OnionAddr, reason: GateReason) {
    let drop = Status::PeerDropped {
        peer: peer.clone(),
        reason,
    };
    tokio::time::timeout(PATIENCE, async {
        loop {
            match status.recv().await {
                Ok(s) if s == drop => break,
                Ok(_) | Err(broadcast::error::RecvError::Lagged(_)) => {}
                Err(broadcast::error::RecvError::Closed) => panic!("the member stopped"),
            }
        }
    })
    .await
    .unwrap_or_else(|_| panic!("timed out waiting for {peer} to be dropped as {reason:?}"));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_box_with_a_passing_gate_character_carries_a_gated_map_between_members_never_online_together()
 {
    let setup = Setup::new().await;
    let a_keys = Arc::new(MemoryKeychain::default());
    let a = setup.app("a", &a_keys).await;
    let map_a = setup.gated_map(&a).await;
    let map_id = map_a.map_id();

    // The box logs its gate character in while running, and joins.
    let box_dir = setup.dir("box");
    let headless = Headless::start(&setup, box_dir.clone()).await;
    let said = setup.box_login(&box_dir, KEEPER, "Box Keeper").await;
    assert!(said.contains("Box Keeper"), "{said}");
    let said = headless.join(&map_a, "box keeper").await;
    assert!(said.contains("switched on"), "{said}");
    eventually("A and the box to sync", || async {
        map_a.peers().values().any(|p| p.synced_at.is_some())
    })
    .await;
    let box_addr = the_peer(&map_a);
    let invite = headless.ask(Request::Invite(map_id.to_string())).await;
    a.installation.shutdown().await.unwrap();

    // B joins from the box's invite with BEE, and gets A's system.
    let b_keys = Arc::new(MemoryKeychain::default());
    let b = setup.app("b", &b_keys).await;
    setup.log_in(&b, BEE, "Bee").await;
    let map_b = b
        .installation
        .join_switched_on(invite.trim().parse().unwrap(), &[BEE])
        .await
        .unwrap()
        .member;
    eventually("B to get A's system through the box", || async {
        systems(&map_b).await == [31000001]
    })
    .await;
    // The box's invite may list A's address too, but only the box is up.
    assert!(map_b.peers().contains_key(&box_addr), "{:?}", map_b.peers());
    let mut status = map_b.status();
    add_system(&map_b, 31000002).await;
    common::synced_with(&map_b, &mut status, &box_addr).await;
    b.installation.shutdown().await.unwrap();

    // A comes back and gets B's system from the box.
    let a = setup.app("a", &a_keys).await;
    let map_a = a.installation.member(map_id).unwrap();
    eventually("A to get B's system through the box", || async {
        systems(&map_a).await == [31000001, 31000002]
    })
    .await;

    // The box lists its character, switched on for the map.
    let listed = headless.ask(Request::Characters).await;
    assert!(listed.contains("Box Keeper (2112000003)"), "{listed}");
    assert!(listed.contains(&map_id.to_string()), "{listed}");
    a.installation.shutdown().await.unwrap();
    headless.stop().await;
}

/// What `switch` and `join` say of a character outside the policy.
const SCOUT_NOT_ALLOWED: &str =
    "Scout (2112000002) isn't in a corporation or alliance this map's access policy allows";

#[tokio::test(flavor = "multi_thread")]
async fn joining_with_a_gate_character_outside_the_policy_is_refused_as_switch_refuses_it() {
    let setup = Setup::new().await;
    let a = setup.app("a", &Arc::new(MemoryKeychain::default())).await;
    let map_a = setup.gated_map(&a).await;
    let box_dir = setup.dir("box");
    let headless = Headless::start(&setup, box_dir.clone()).await;
    setup.box_login(&box_dir, SCOUT, "Scout").await;
    setup.box_login(&box_dir, KEEPER, "Box Keeper").await;

    let refused = headless
        .try_ask(Request::Join {
            invite: map_a.invite().await.unwrap().to_string(),
            character: Some("Scout".into()),
        })
        .await
        .unwrap_err();

    assert_eq!(refused.kind, ErrorKind::NotAllowed);
    assert_eq!(refused.message, SCOUT_NOT_ALLOWED);
    let listed = headless.ask(Request::List).await;
    assert!(listed.contains("no maps"), "{listed}");

    // Joined with a character that passes, `switch` refuses it the same way.
    headless.join(&map_a, "Box Keeper").await;
    let refused = headless
        .try_ask(Request::Switch {
            map: map_a.map_id().to_string(),
            character: "Scout".into(),
            on: true,
        })
        .await
        .unwrap_err();
    assert_eq!(refused.kind, ErrorKind::NotAllowed);
    assert_eq!(refused.message, SCOUT_NOT_ALLOWED);
    a.installation.shutdown().await.unwrap();
    headless.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn joining_a_gated_map_the_box_is_in_leaves_its_characters_as_they_are() {
    let setup = Setup::new().await;
    let a = setup.app("a", &Arc::new(MemoryKeychain::default())).await;
    let map_a = setup.gated_map(&a).await;
    let map_id = map_a.map_id();
    let box_dir = setup.dir("box");
    let headless = Headless::start(&setup, box_dir.clone()).await;
    setup.box_login(&box_dir, KEEPER, "Box Keeper").await;
    let without = Request::Join {
        invite: map_a.invite().await.unwrap().to_string(),
        character: None,
    };

    // Not in it yet, it needs a character.
    let refused = headless.try_ask(without.clone()).await.unwrap_err();
    assert_eq!(refused.kind, ErrorKind::InvalidArgument);
    assert!(refused.message.contains("--character"), "{refused}");
    let listed = headless.ask(Request::List).await;
    assert!(listed.contains("no maps"), "{listed}");

    headless.join(&map_a, "Box Keeper").await;
    eventually("the box to have the map", || async {
        headless.ask(Request::List).await.contains("Night Ops")
    })
    .await;
    let had = format!(
        "you already had every address in this invite to {map_id} (Night Ops); trying them again\n"
    );
    assert_eq!(headless.ask(without).await, had);

    // Scout isn't even logged in here.
    let said = headless.join(&map_a, "Scout").await;
    assert!(said.starts_with(&had), "{said}");
    assert!(said.contains("polarized-headless switch"), "{said}");
    let characters = headless.ask(Request::Characters).await;
    assert!(characters.contains(&map_id.to_string()), "{characters}");
    a.installation.shutdown().await.unwrap();
    headless.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn joining_with_a_gate_character_esi_can_not_check_is_refused() {
    let setup = Setup::new().await;
    let a = setup.app("a", &Arc::new(MemoryKeychain::default())).await;
    let map_a = setup.gated_map(&a).await;
    let box_dir = setup.dir("box");
    let headless = Headless::start(&setup, box_dir.clone()).await;
    setup.box_login(&box_dir, KEEPER, "Box Keeper").await;
    setup.sso.set_public_down(true);

    let refused = headless
        .try_ask(Request::Join {
            invite: map_a.invite().await.unwrap().to_string(),
            character: Some("Box Keeper".into()),
        })
        .await
        .unwrap_err();

    assert_eq!(refused.kind, ErrorKind::EsiUnreachable);
    assert!(
        refused.message.contains("ESI can't be reached"),
        "{refused}"
    );
    let listed = headless.ask(Request::List).await;
    assert!(listed.contains("no maps"), "{listed}");
    a.installation.shutdown().await.unwrap();
    headless.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn joining_with_a_gate_character_esi_leaves_out_of_its_answer_is_refused_as_unchecked() {
    let setup = Setup::new().await;
    let a = setup.app("a", &Arc::new(MemoryKeychain::default())).await;
    let map_a = setup.gated_map(&a).await;
    let box_dir = setup.dir("box");
    let headless = Headless::start(&setup, box_dir.clone()).await;
    setup.box_login(&box_dir, KEEPER, "Box Keeper").await;
    setup.sso.leave_out_affiliation(KEEPER);

    let refused = headless
        .try_ask(Request::Join {
            invite: map_a.invite().await.unwrap().to_string(),
            character: Some("Box Keeper".into()),
        })
        .await
        .unwrap_err();

    assert_eq!(refused.kind, ErrorKind::EsiUnreachable);
    assert!(
        refused.message.contains("gave no answer for it"),
        "{refused}"
    );
    let listed = headless.ask(Request::List).await;
    assert!(listed.contains("no maps"), "{listed}");
    a.installation.shutdown().await.unwrap();
    headless.stop().await;
}

/// What `polarized-headless invite` answers for `map` of `installation`.
async fn ask_for_invite(
    installation: &Installation,
    logins: &Characters,
    map: &Member,
) -> Result<String, CommandError> {
    let request = Request::Invite(map.map_id().to_string());
    command::execute(installation, logins, &request, Mode::Live, |_| {}).await
}

#[tokio::test]
async fn a_busy_disk_delays_an_invite_but_does_not_refuse_it() {
    let setup = Setup::new().await;
    let a = setup.app("a", &Arc::new(MemoryKeychain::default())).await;
    let map = setup.gated_map(&a).await;
    let expected = map.invite().await.unwrap();
    let stall = map.stall_files().await;

    tokio::time::pause();
    let mut asking = pin!(ask_for_invite(&a.installation, &a.characters, &map));
    tokio::select! {
        // Asks for the invite first, so its time has begun to run.
        biased;
        answer = &mut asking => panic!("the disk is still busy: {answer:?}"),
        () = pass(INVITE_TIMEOUT * 2) => {}
    }
    tokio::time::resume();

    drop(stall);
    assert_eq!(asking.await.unwrap(), format!("{expected}\n"));
    a.installation.shutdown().await.unwrap();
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
async fn an_invite_is_refused_when_the_maps_service_never_comes_up() {
    let setup = Setup::new().await;
    let a = setup.app("a", &Arc::new(MemoryKeychain::default())).await;
    // No network: the service never comes up.
    let offline = Installation::open(setup.dir("offline"), Offline)
        .await
        .unwrap();
    let map = offline
        .create_map(MapName::new("Chain".into()).unwrap())
        .await
        .unwrap();

    tokio::time::pause();
    let started = tokio::time::Instant::now();
    let refused = ask_for_invite(&offline, &a.characters, &map)
        .await
        .unwrap_err();
    assert!(started.elapsed() >= INVITE_TIMEOUT);
    tokio::time::resume();

    assert_eq!(refused.kind, ErrorKind::Network);
    assert!(refused.message.contains("onion service"), "{refused}");
    offline.shutdown().await.unwrap();
    a.installation.shutdown().await.unwrap();
}

/// Every file and directory under `dir`, with each file's contents.
fn snapshot(dir: &Path) -> std::collections::BTreeMap<PathBuf, Option<Vec<u8>>> {
    let mut found = std::collections::BTreeMap::new();
    let mut todo = vec![dir.to_owned()];
    while let Some(dir) = todo.pop() {
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                found.insert(path.clone(), None);
                todo.push(path);
            } else {
                found.insert(path.clone(), Some(std::fs::read(&path).unwrap()));
            }
        }
    }
    found
}

#[tokio::test(flavor = "multi_thread")]
async fn a_refused_join_leaves_the_data_directory_as_it_was_while_nothing_runs() {
    let setup = Setup::new().await;
    let a = setup.app("a", &Arc::new(MemoryKeychain::default())).await;
    let map_a = setup.gated_map(&a).await;
    let invite = map_a.invite().await.unwrap().to_string();
    let box_dir = setup.dir("box");
    // An installation with characters, and nothing running on it.
    setup.box_login(&box_dir, KEEPER, "Box Keeper").await;
    setup.box_login(&box_dir, SCOUT, "Scout").await;
    setup.box_login(&box_dir, BEE, "Bee").await;
    gate::token_store(&box_dir).delete_gate(BEE).unwrap();
    let config = setup.config(&box_dir);
    let before = snapshot(&box_dir);
    let join = |character: &str| Request::Join {
        invite: invite.clone(),
        character: Some(character.to_owned()),
    };

    for (character, kind) in [
        ("Nobody", ErrorKind::UnknownCharacter),
        ("Bee", ErrorKind::NoGateLogin),
        ("Scout", ErrorKind::NotAllowed),
    ] {
        let refused = client::request(&config, &join(character))
            .await
            .unwrap_err();
        assert_eq!(refused.kind, kind, "{character}: {refused}");
        assert_eq!(snapshot(&box_dir), before, "{character}: something changed");
    }
    setup.sso.set_public_down(true);
    let refused = client::request(&config, &join("Box Keeper"))
        .await
        .unwrap_err();
    assert_eq!(refused.kind, ErrorKind::EsiUnreachable, "{refused}");
    assert_eq!(snapshot(&box_dir), before, "ESI down: something changed");
    a.installation.shutdown().await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_box_whose_gate_character_is_taken_off_the_acl_is_dropped_and_switches_it_off() {
    let setup = Setup::new().await;
    let a = setup.app("a", &Arc::new(MemoryKeychain::default())).await;
    let map_a = setup.gated_map(&a).await;
    map_a.sign_acl(true, vec![ARR, KEEPER]).await.unwrap();
    let box_dir = setup.dir("box");
    let headless = Headless::start(&setup, box_dir.clone()).await;
    setup.box_login(&box_dir, KEEPER, "Box Keeper").await;
    headless.join(&map_a, &KEEPER.to_string()).await;
    eventually("A and the box to sync", || async {
        map_a.peers().values().any(|p| p.synced_at.is_some())
    })
    .await;
    let box_addr = the_peer(&map_a);
    let mut status = map_a.status();

    map_a.sign_acl(true, vec![ARR]).await.unwrap();

    dropped(&mut status, &box_addr, GateReason::NotAdmitted).await;
    eventually("A to forget the box", || async {
        !map_a.known_peers().contains(&box_addr)
    })
    .await;
    // The box hears why: the new ACL, and A's GateDrop.
    let dropped_us = RefusalReason::OurCharactersRefused(GateReason::NotAdmitted).to_string();
    eventually("the box to see A refuse its character", || async {
        headless.ask(Request::List).await.contains(&dropped_us)
    })
    .await;
    eventually("the box to switch its character off", || async {
        headless
            .ask(Request::Characters)
            .await
            .contains("switched on in no map")
    })
    .await;
    // Nor can it be switched on again: it isn't on the ACL.
    let refused = headless
        .try_ask(Request::Switch {
            map: map_a.map_id().to_string(),
            character: "Box Keeper".into(),
            on: true,
        })
        .await
        .unwrap_err();
    assert_eq!(refused.kind, ErrorKind::NotAdmitted);
    assert!(refused.message.contains("ACL"), "{refused}");
    a.installation.shutdown().await.unwrap();
    headless.stop().await;
}

/// How often the one member that re-checks quickly does so, in the tests
/// where a gate character leaves the allowed corporation.
const QUICK_RECHECK: Duration = Duration::from_millis(200);

#[tokio::test(flavor = "multi_thread")]
async fn a_box_whose_gate_character_leaves_the_allowed_corporation_is_dropped_by_peers() {
    let setup = Setup::new().await;
    let a = setup
        .app_rechecking(
            "a",
            &Arc::new(MemoryKeychain::default()),
            RecheckTiming::Every(QUICK_RECHECK),
        )
        .await;
    let map_a = setup.gated_map(&a).await;
    let map_id = map_a.map_id();
    let box_dir = setup.dir("box");
    let headless = Headless::start(&setup, box_dir.clone()).await;
    setup.box_login(&box_dir, KEEPER, "Box Keeper").await;
    headless.join(&map_a, "Box Keeper").await;
    eventually("A and the box to sync", || async {
        map_a.peers().values().any(|p| p.synced_at.is_some())
    })
    .await;
    let box_addr = the_peer(&map_a);
    let mut status = map_a.status();

    // Box Keeper moves to a corporation the policy doesn't allow.
    setup.sso.set_affiliation(KEEPER, OTHER_CORP, None);

    dropped(&mut status, &box_addr, GateReason::NotAllowed).await;
    let dropped_us = RefusalReason::OurCharactersRefused(GateReason::NotAllowed).to_string();
    eventually("the box to see A refuse its character", || async {
        headless.ask(Request::List).await.contains(&dropped_us)
    })
    .await;
    // The box acts on its own re-check, an hour after its last, not on a
    // peer's word: Box Keeper is still switched on for the map.
    let listed = headless.ask(Request::Characters).await;
    assert!(listed.contains(&map_id.to_string()), "{listed}");

    // A's edits no longer reach the box.
    add_system(&map_a, 31000002).await;
    tokio::time::sleep(5 * QUICK_RECHECK).await;
    headless.stop().await;
    a.installation.shutdown().await.unwrap();
    let the_box = setup.app("box", &Arc::new(MemoryKeychain::default())).await;
    let map_box = the_box.installation.member(map_id).unwrap();
    assert_eq!(systems(&map_box).await, [31000001]);
    the_box.installation.shutdown().await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_box_whose_gate_character_leaves_the_allowed_corporation_switches_it_off() {
    let setup = Setup::new().await;
    // A's own re-check is an hour off, so only the box can notice.
    let a = setup.app("a", &Arc::new(MemoryKeychain::default())).await;
    let map_a = setup.gated_map(&a).await;
    let box_dir = setup.dir("box");
    let quick = RecheckTiming::Every(QUICK_RECHECK);
    let headless = Headless::start_rechecking(&setup, box_dir.clone(), quick).await;
    setup.box_login(&box_dir, KEEPER, "Box Keeper").await;
    headless.join(&map_a, "Box Keeper").await;
    eventually("A and the box to sync", || async {
        map_a.peers().values().any(|p| p.synced_at.is_some())
    })
    .await;
    // Re-checks that still pass leave it on.
    tokio::time::sleep(5 * QUICK_RECHECK).await;
    let listed = headless.ask(Request::Characters).await;
    assert!(listed.contains(&map_a.map_id().to_string()), "{listed}");

    // Box Keeper moves to a corporation the policy doesn't allow.
    setup.sso.set_affiliation(KEEPER, OTHER_CORP, None);

    eventually("the box to switch its character off", || async {
        headless
            .ask(Request::Characters)
            .await
            .contains("switched on in no map")
    })
    .await;
    headless.stop().await;
    a.installation.shutdown().await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn logout_deletes_the_gate_login_and_switches_the_character_off_everywhere() {
    let setup = Setup::new().await;
    let a = setup.app("a", &Arc::new(MemoryKeychain::default())).await;
    let map_a = setup.gated_map(&a).await;
    let box_dir = setup.dir("box");
    let headless = Headless::start(&setup, box_dir.clone()).await;
    setup.box_login(&box_dir, KEEPER, "Box Keeper").await;
    headless.join(&map_a, "Box Keeper").await;
    let tokens = gate::token_store(&box_dir);
    assert!(tokens.load_gate(KEEPER).unwrap().is_some());

    let said = headless.ask(Request::Logout("Box Keeper".into())).await;

    assert!(said.contains(&map_a.map_id().to_string()), "{said}");
    assert!(tokens.load_gate(KEEPER).unwrap().is_none());
    let listed = headless.ask(Request::Characters).await;
    assert!(listed.contains("no characters"), "{listed}");
    a.installation.shutdown().await.unwrap();
    headless.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn login_completes_from_a_pasted_redirect_while_nothing_runs() {
    let setup = Setup::new().await;
    let box_dir = setup.dir("box");
    setup.sso.will_log_in(KEEPER, "Box Keeper");
    let (paste, pasted) = mpsc::channel(1);
    let browser = Arc::new(setup.sso.browser_that_can_not_load_the_callback());

    let config = setup.config(&box_dir);
    let logging_in = login::login(&config, browser, pasted);
    let pasting = async {
        eventually("the browser to be sent back", || async {
            !setup.sso.unloaded_callbacks().is_empty()
        })
        .await;
        let url = setup.sso.unloaded_callbacks().pop().unwrap();
        paste.send(url.to_string()).await.unwrap();
    };
    let (said, ()) = tokio::join!(logging_in, pasting);

    let said = said.unwrap();
    assert!(said.contains("Box Keeper"), "{said}");
    use std::os::unix::fs::PermissionsExt;
    let file = box_dir.join(gate::TOKEN_FILE);
    let mode = std::fs::metadata(&file).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600);
    let headless = Headless::start(&setup, box_dir.clone()).await;
    let listed = headless.ask(Request::Characters).await;
    assert!(
        listed.contains("Box Keeper (2112000003)  gate login"),
        "{listed}"
    );
    headless.stop().await;
}
