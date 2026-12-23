//! Two installations sync a gated map through the handshake's gate step,
//! with the app's own gate services: gate tokens from each character's gate
//! login, checked against a fake EVE SSO's keys, and affiliations from its
//! fake ESI.

use std::any::Any;
use std::future::Future;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use polarized_app::topic::{
    ActiveMapPeers, CharacterId, Characters, CheckVerdict, EntityName, GateStanding, PeerLine,
    PeersGate, PolicyIds, PolicyKind, PolicyName, SwitchOutcome, UiMapId,
};
use polarized_app::{Clipboard, Login, Network, OpenOptions, Shell, Sink, TorStatus, UiEvent};
use polarized_esi::Keychain;
use polarized_esi::fake::{FakeCategory, FakeSso, MemoryKeychain};
use polarized_runtime::MemoryNetwork;
use tokio::sync::watch;

const ARR: u64 = 2112625428;
const BEE: u64 = 2112000001;
const SCOUT: u64 = 2112000002;

const CORP: u32 = 109299958;
const OTHER_CORP: u32 = 98388312;

const PATIENCE: Duration = Duration::from_secs(20);

#[derive(Default)]
struct Recorder(Mutex<Vec<(&'static str, Box<dyn Any + Send>)>>);

impl Sink for Recorder {
    fn emit<E: UiEvent>(&self, event: &E) {
        self.0
            .lock()
            .unwrap()
            .push((E::NAME, Box::new(event.clone())));
    }
}

impl Recorder {
    fn all<E: UiEvent>(&self) -> Vec<E> {
        self.0
            .lock()
            .unwrap()
            .iter()
            .filter(|(name, _)| *name == E::NAME)
            .map(|(_, value)| value.downcast_ref::<E>().unwrap().clone())
            .collect()
    }

    fn last<E: UiEvent>(&self) -> Option<E> {
        self.0
            .lock()
            .unwrap()
            .iter()
            .rev()
            .find(|(name, _)| *name == E::NAME)
            .map(|(_, value)| value.downcast_ref::<E>().unwrap().clone())
    }
}

#[derive(Clone, Default)]
struct FakeClipboard(Arc<Mutex<Option<String>>>);

impl Clipboard for FakeClipboard {
    fn read_text(&mut self) -> Result<Option<String>, String> {
        Ok(self.0.lock().unwrap().clone())
    }

    fn write_text(&mut self, text: &str) -> Result<(), String> {
        *self.0.lock().unwrap() = Some(text.to_owned());
        Ok(())
    }
}

struct Setup {
    sso: FakeSso,
    network: MemoryNetwork,
}

/// One installation: its data directory and its keychain, kept across
/// restarts.
struct Node {
    dir: tempfile::TempDir,
    keychain: Arc<MemoryKeychain>,
}

impl Setup {
    async fn new() -> Self {
        let sso = FakeSso::start().await;
        sso.set_affiliation(ARR, CORP, None);
        sso.set_affiliation(BEE, CORP, None);
        sso.set_affiliation(SCOUT, OTHER_CORP, None);
        Self {
            sso,
            network: MemoryNetwork::new(),
        }
    }

    async fn open(&self, node: &Node) -> Shell<Recorder> {
        let (_, tor) = watch::channel(TorStatus::Ready);
        let options = OpenOptions {
            network: Network {
                transport: Arc::new(self.network.transport()),
                tor,
            },
            ..OpenOptions::default()
        };
        let login = Login {
            config: self.sso.config(),
            esi: self.sso.esi_config(),
            keychain: node.keychain.clone(),
            browser: Arc::new(self.sso.browser()),
        };
        Shell::open_with(node.dir.path(), Recorder::default(), login, options)
            .await
            .unwrap()
    }

    /// Logs `character` in, with its gate login.
    async fn log_in(&self, shell: &Shell<Recorder>, character: u64, name: &str) {
        self.sso.will_log_in(character, name);
        shell.login_character().await.unwrap();
        self.sso.will_log_in(character, name);
        shell
            .gate_login_character(CharacterId(character))
            .await
            .unwrap();
    }
}

fn node() -> Node {
    Node {
        dir: tempfile::tempdir().unwrap(),
        keychain: Arc::new(MemoryKeychain::default()),
    }
}

async fn switch_on(shell: &Shell<Recorder>, character: u64, map: &UiMapId) {
    let outcome = shell
        .set_character_switch(CharacterId(character), map.clone(), true)
        .await
        .unwrap();
    assert_eq!(outcome, SwitchOutcome::Switched);
}

async fn invite(shell: &Shell<Recorder>, map: &UiMapId) -> String {
    let clipboard = FakeClipboard::default();
    shell.watch_clipboard_every(clipboard.clone(), Duration::from_millis(10));
    shell.copy_invite(map.clone()).await.unwrap();
    let text = clipboard.0.lock().unwrap().clone();
    text.expect("the invite is on the clipboard")
}

async fn eventually<F: Future<Output = bool>>(what: &str, mut check: impl FnMut() -> F) {
    let deadline = tokio::time::Instant::now() + PATIENCE;
    while !check().await {
        assert!(
            tokio::time::Instant::now() < deadline,
            "gave up waiting for {what}"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

fn arrived(shell: &Shell<Recorder>, map: &UiMapId) -> bool {
    shell
        .list_maps()
        .into_iter()
        .any(|m| m.map_id == *map && m.arrived)
}

/// B joins a gated map, then switches a passing character on: it dials at
/// once, without waiting for the redial interval or a restart.
async fn join_with(setup: &Setup, b: &Node, invite: String, character: u64) -> Shell<Recorder> {
    let shell = setup.open(b).await;
    setup.log_in(&shell, character, "Joiner").await;
    join(&shell, invite, character).await;
    shell
}

/// `shell` joins a gated map and switches `character` on.
async fn join(shell: &Shell<Recorder>, invite: String, character: u64) {
    let map = shell.join_map(invite).await.unwrap();
    shell.confirm_shared_characters().await.unwrap();
    switch_on(shell, character, &map).await;
}

/// Waits for `map` to arrive at `b`. On a timeout it says how B stands
/// with its peers, such as why a handshake was refused (#216).
async fn wait_for_arrival(b: &Shell<Recorder>, map: &UiMapId) {
    let deadline = tokio::time::Instant::now() + PATIENCE;
    while !arrived(b, map) {
        assert!(
            tokio::time::Instant::now() < deadline,
            "gave up waiting for the gated map to arrive\nB's maps: {:#?}\nB's peers: {:#?}",
            b.list_maps(),
            b.get_active_map_peers(),
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

#[tokio::test]
async fn members_whose_characters_pass_sync_a_gated_map() {
    let setup = Setup::new().await;
    let (a_node, b_node) = (node(), node());
    let a = setup.open(&a_node).await;
    setup.log_in(&a, ARR, "Arr Glarks").await;
    let map = a
        .create_gated_map(
            "Night Ops".into(),
            PolicyIds {
                corp_ids: vec![CORP],
                alliance_ids: vec![],
            },
        )
        .await
        .unwrap();
    switch_on(&a, ARR, &map).await;
    let invite = invite(&a, &map).await;

    let b = join_with(&setup, &b_node, invite, BEE).await;

    wait_for_arrival(&b, &map).await;
}

#[tokio::test]
async fn a_gated_map_left_and_joined_again_shows_no_earlier_check() {
    let setup = Setup::new().await;
    let (a_node, b_node) = (node(), node());
    let a = setup.open(&a_node).await;
    setup.log_in(&a, ARR, "Arr Glarks").await;
    let map = a
        .create_gated_map(
            "Night Ops".into(),
            PolicyIds {
                corp_ids: vec![CORP],
                alliance_ids: vec![],
            },
        )
        .await
        .unwrap();
    switch_on(&a, ARR, &map).await;
    let invite = invite(&a, &map).await;
    let b = setup.open(&b_node).await;
    setup.log_in(&b, BEE, "Joiner").await;
    b.join_map(invite.clone()).await.unwrap();
    // BEE's check in the map in each push that lists the map, in order.
    let checks = || {
        b.sink()
            .all::<Characters>()
            .into_iter()
            .flat_map(|t| t.characters)
            .flat_map(|c| c.switches)
            .filter(|s| s.map_id == map)
            .map(|s| s.check)
            .collect::<Vec<_>>()
    };
    let before = checks();
    assert_eq!(before.last(), Some(&Some(CheckVerdict::Passes)));

    b.leave_map(map.clone()).await.unwrap();
    b.join_map(invite).await.unwrap();

    let after = checks().split_off(before.len());
    assert_eq!(after.first(), Some(&None), "not checked yet");
    assert_eq!(after.last(), Some(&Some(CheckVerdict::Passes)));
}

#[tokio::test]
async fn a_gate_login_revoked_during_a_session_is_forgotten_and_the_character_stays_on() {
    let setup = Setup::new().await;
    let (a_node, b_node) = (node(), node());
    let a = setup.open(&a_node).await;
    setup.log_in(&a, ARR, "Arr Glarks").await;
    let map = a
        .create_gated_map(
            "Night Ops".into(),
            PolicyIds {
                corp_ids: vec![CORP],
                alliance_ids: vec![],
            },
        )
        .await
        .unwrap();
    switch_on(&a, ARR, &map).await;
    let invite = invite(&a, &map).await;
    let b = setup.open(&b_node).await;
    setup.sso.will_log_in(BEE, "Joiner");
    b.login_character().await.unwrap();
    // Only BEE's gate token lives under a minute, so B renews it within
    // seconds of the handshake. A's tokens keep their usual lifetime, as in
    // the end-to-end test, so A's side of the handshake refreshes nothing.
    setup.sso.set_access_token_lifetime(40);
    setup.sso.will_log_in(BEE, "Joiner");
    b.gate_login_character(CharacterId(BEE)).await.unwrap();
    join(&b, invite, BEE).await;
    wait_for_arrival(&b, &map).await;
    let bee = |topic: Characters| {
        topic
            .characters
            .into_iter()
            .find(|c| c.character_id == CharacterId(BEE))
            .unwrap()
    };
    assert!(bee(b.get_characters()).gate_login);

    setup.sso.revoke_gate(BEE);

    eventually("B to forget BEE's gate login", || async {
        b.sink()
            .last::<Characters>()
            .is_some_and(|t| !bee(t).gate_login)
    })
    .await;
    let pushed = bee(b.sink().last::<Characters>().unwrap());
    let switch = pushed.switches.iter().find(|s| s.map_id == map).unwrap();
    assert!(switch.on && switch.gated, "it stays switched on");
    assert!(node_has_no_gate_login(&b_node, BEE));
}

fn node_has_no_gate_login(node: &Node, character: u64) -> bool {
    node.keychain.load_gate(character).unwrap().is_none()
}

#[tokio::test]
async fn a_member_whose_character_fails_never_gets_a_gated_map() {
    let setup = Setup::new().await;
    let (a_node, b_node) = (node(), node());
    let a = setup.open(&a_node).await;
    setup.log_in(&a, ARR, "Arr Glarks").await;
    let map = a
        .create_gated_map(
            "Night Ops".into(),
            PolicyIds {
                corp_ids: vec![CORP],
                alliance_ids: vec![],
            },
        )
        .await
        .unwrap();
    switch_on(&a, ARR, &map).await;
    let invite = invite(&a, &map).await;
    // The scout passes on B's side (its cache says so), but A looks it up.
    setup.sso.set_affiliation(SCOUT, CORP, None);
    let b = setup.open(&b_node).await;
    setup.log_in(&b, SCOUT, "Scout").await;
    let joined = b.join_map(invite).await.unwrap();
    b.confirm_shared_characters().await.unwrap();
    switch_on(&b, SCOUT, &joined).await;
    setup.sso.set_affiliation(SCOUT, OTHER_CORP, None);
    b.shutdown().await;
    drop(b);

    let b = setup.open(&b_node).await;

    eventually("A to refuse the scout", || async {
        b.list_maps()
            .into_iter()
            .any(|m| m.map_id == map && m.refusal.is_some())
    })
    .await;
    assert!(!arrived(&b, &map));
}

#[tokio::test]
async fn logging_out_a_gate_character_pushes_that_you_are_no_longer_shown_as_it() {
    let setup = Setup::new().await;
    let a_node = node();
    let a = setup.open(&a_node).await;
    setup.log_in(&a, ARR, "Arr Glarks").await;
    let map = a
        .create_gated_map(
            "Night Ops".into(),
            PolicyIds {
                corp_ids: vec![CORP],
                alliance_ids: vec![],
            },
        )
        .await
        .unwrap();
    switch_on(&a, ARR, &map).await;
    let pushed = || a.sink().last::<ActiveMapPeers>().unwrap();
    let shown_as = || pushed().gate.unwrap().shown_as;
    assert_eq!(shown_as(), ["Arr Glarks"]);
    // Anything else that pushes the topic, such as the switch reaching the
    // roster, must come before the logout, or it would hide a missing push.
    tokio::time::sleep(Duration::from_secs(1)).await;

    a.logout_character(CharacterId(ARR)).await.unwrap();

    assert!(shown_as().is_empty());
    assert_eq!(pushed(), a.get_active_map_peers());
}

#[tokio::test]
async fn the_network_menu_shows_the_policy_who_you_are_shown_as_and_each_peers_gate_characters() {
    let setup = Setup::new().await;
    setup
        .sso
        .set_name(CORP.into(), FakeCategory::Corporation, "Night Owls");
    setup
        .sso
        .set_name(BEE, FakeCategory::Character, "Bee Joiner");
    let (a_node, b_node) = (node(), node());
    let a = setup.open(&a_node).await;
    setup.log_in(&a, ARR, "Arr Glarks").await;
    let map = a
        .create_gated_map(
            "Night Ops".into(),
            PolicyIds {
                corp_ids: vec![CORP],
                alliance_ids: vec![],
            },
        )
        .await
        .unwrap();
    switch_on(&a, ARR, &map).await;
    let invite = invite(&a, &map).await;
    assert!(a.list_maps()[0].gated, "the map button shows the lock");

    let b = join_with(&setup, &b_node, invite, BEE).await;
    wait_for_arrival(&b, &map).await;

    eventually("A to show BEE by name", || async {
        let peers = a.get_active_map_peers();
        peers.peers.first().is_some_and(|p| {
            p.characters.first().is_some_and(|c| {
                c.name.is_some() && c.corporation.as_ref().is_some_and(|e| e.name.is_some())
            })
        })
    })
    .await;
    let peers = a.get_active_map_peers();
    let PeersGate {
        policy, shown_as, ..
    } = peers.gate.clone().expect("the map is gated");
    assert_eq!(
        policy,
        [PolicyName {
            id: CORP,
            kind: PolicyKind::Corporation,
            name: Some("Night Owls".into()),
        }]
    );
    assert_eq!(shown_as, ["Arr Glarks"]);
    let peer = &peers.peers[0];
    assert_eq!(peer.state, PeerLine::Connected);
    let [bee] = peer.characters.as_slice() else {
        panic!("one gate character: {:?}", peer.characters);
    };
    assert_eq!(bee.character_id, CharacterId(BEE));
    assert_eq!(bee.name.as_deref(), Some("Bee Joiner"));
    assert_eq!(
        bee.corporation,
        Some(EntityName {
            id: CORP,
            name: Some("Night Owls".into()),
        })
    );
    assert_eq!(bee.alliance, None);
    assert!(
        matches!(bee.gate, GateStanding::Passes { .. }),
        "{:?}",
        bee.gate
    );
    assert!(!bee.left_out, "it passes, so it is in the session");
}
