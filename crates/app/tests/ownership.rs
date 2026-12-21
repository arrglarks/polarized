//! A gated map's owner makes members managers and removes them, hands
//! ownership over, and is asked before leaving (ADR 0018, #406). The Network
//! menu names members by their characters on the roster. Two installations
//! share an in-memory network, with a fake EVE SSO and ESI.

use std::any::Any;
use std::future::Future;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use polarized_app::topic::{
    ActiveMapPeers, CharacterId, LeaveOutcome, OwnershipControls, PolicyIds, RoleMember,
    SwitchOutcome, UiMapId,
};
use polarized_app::{Clipboard, Login, Network, OpenOptions, Shell, Sink, TorStatus, UiEvent};
use polarized_esi::fake::{FakeSso, MemoryKeychain};
use polarized_runtime::MemoryNetwork;
use tokio::sync::watch;

const ARR: u64 = 2112625428;
const BEE: u64 = 2112000001;

const CORP: u32 = 109299958;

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

impl Setup {
    async fn new() -> Self {
        let sso = FakeSso::start().await;
        sso.set_affiliation(ARR, CORP, None);
        sso.set_affiliation(BEE, CORP, None);
        Self {
            sso,
            network: MemoryNetwork::new(),
        }
    }

    async fn open(&self, dir: &tempfile::TempDir) -> Shell<Recorder> {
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
            keychain: Arc::new(MemoryKeychain::default()),
            browser: Arc::new(self.sso.browser()),
        };
        Shell::open_with(dir.path(), Recorder::default(), login, options)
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

    /// A creates the gated map "Night Ops" with Arr Glarks switched on.
    async fn owner(&self, dir: &tempfile::TempDir) -> (Shell<Recorder>, UiMapId) {
        let a = self.open(dir).await;
        self.log_in(&a, ARR, "Arr Glarks").await;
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
        (a, map)
    }

    /// B joins A's map with Bee Joiner switched on, and waits until A can
    /// pick it as a manager.
    async fn member(
        &self,
        dir: &tempfile::TempDir,
        a: &Shell<Recorder>,
        map: &UiMapId,
    ) -> Shell<Recorder> {
        let b = self.open(dir).await;
        self.log_in(&b, BEE, "Bee Joiner").await;
        b.join_map(invite(a, map).await).await.unwrap();
        b.confirm_shared_characters().await.unwrap();
        switch_on(&b, BEE, map).await;
        eventually("A to offer Bee Joiner as a manager", || async {
            controls(a).is_some_and(|c| c.candidates.iter().any(|m| m.characters == ["Bee Joiner"]))
        })
        .await;
        b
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

/// The ownership controls of the `active_map_peers` topic as last pushed.
fn controls(shell: &Shell<Recorder>) -> Option<OwnershipControls> {
    shell.sink().last::<ActiveMapPeers>()?.ownership
}

/// The one candidate named `name` in `shell`'s controls.
fn candidate(shell: &Shell<Recorder>, name: &str) -> RoleMember {
    controls(shell)
        .unwrap()
        .candidates
        .into_iter()
        .find(|m| m.characters == [name])
        .unwrap()
}

fn names(members: &[RoleMember]) -> Vec<&str> {
    members
        .iter()
        .flat_map(|m| m.characters.iter().map(String::as_str))
        .collect()
}

#[tokio::test]
async fn the_owner_makes_a_member_picked_by_its_characters_a_manager_and_removes_it() {
    let setup = Setup::new().await;
    let (a_dir, b_dir) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (a, map) = setup.owner(&a_dir).await;
    let b = setup.member(&b_dir, &a, &map).await;
    let owner = controls(&a).unwrap();
    assert!(owner.is_owner && !owner.frozen);
    assert!(owner.managers.is_empty());
    let bee = candidate(&a, "Bee Joiner");

    a.add_manager(map.clone(), bee.key.clone()).await.unwrap();

    let owner = controls(&a).unwrap();
    assert_eq!(names(&owner.managers), ["Bee Joiner"]);
    assert!(owner.candidates.is_empty(), "a manager isn't offered again");
    eventually("B to learn of the managers", || async {
        b.get_active_map_peers()
            .ownership
            .is_some_and(|c| !c.is_owner && !c.frozen)
    })
    .await;
    let member = b.get_active_map_peers().ownership.unwrap();
    assert!(
        member.managers.is_empty() && member.candidates.is_empty(),
        "only the owner picks"
    );
    // The ACL section lists the managers for everyone but the owner, whose
    // controls already list them.
    let acl = |shell: &Shell<Recorder>| shell.get_active_map_peers().gate.unwrap().acl.unwrap();
    assert_eq!(acl(&a).managers, None);
    eventually("B's ACL section to list the manager", || async {
        acl(&b).managers.is_some_and(|m| m.len() == 1 && m[0].you)
    })
    .await;
    let refused = b.add_manager(map.clone(), bee.key.clone()).await;
    assert!(refused.is_err(), "only the owner adds managers");

    a.remove_manager(map.clone(), bee.key.clone())
        .await
        .unwrap();

    let owner = controls(&a).unwrap();
    assert!(owner.managers.is_empty());
    assert_eq!(names(&owner.candidates), ["Bee Joiner"]);
    a.shutdown().await;
    b.shutdown().await;
}

#[tokio::test]
async fn the_owner_hands_over_to_a_manager_who_makes_the_previous_owner_a_manager() {
    let setup = Setup::new().await;
    let (a_dir, b_dir) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (a, map) = setup.owner(&a_dir).await;
    let b = setup.member(&b_dir, &a, &map).await;
    let bee = candidate(&a, "Bee Joiner");
    let not_yet = a.hand_over_ownership(map.clone(), bee.key.clone()).await;
    assert!(not_yet.is_err(), "only to a manager");
    a.add_manager(map.clone(), bee.key.clone()).await.unwrap();

    a.hand_over_ownership(map.clone(), bee.key.clone())
        .await
        .unwrap();

    assert!(!controls(&a).unwrap().is_owner);
    eventually("B to own the map and offer to keep A on", || async {
        controls(&b).is_some_and(|c| c.is_owner && c.previous_owner.is_some())
    })
    .await;
    let previous = controls(&b).unwrap().previous_owner.unwrap();
    assert_eq!(previous.characters, ["Arr Glarks"]);
    assert!(a.add_manager(map.clone(), bee.key.clone()).await.is_err());

    b.add_manager(map.clone(), previous.key.clone())
        .await
        .unwrap();

    let owner = controls(&b).unwrap();
    assert_eq!(owner.previous_owner, None);
    assert_eq!(names(&owner.managers), ["Arr Glarks"]);
    a.shutdown().await;
    b.shutdown().await;
}

#[tokio::test]
async fn the_new_owner_can_decline_to_keep_the_previous_owner_on() {
    let setup = Setup::new().await;
    let (a_dir, b_dir) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (a, map) = setup.owner(&a_dir).await;
    let b = setup.member(&b_dir, &a, &map).await;
    let bee = candidate(&a, "Bee Joiner");
    a.add_manager(map.clone(), bee.key.clone()).await.unwrap();
    a.hand_over_ownership(map.clone(), bee.key.clone())
        .await
        .unwrap();
    eventually("B to offer to keep A on", || async {
        controls(&b).is_some_and(|c| c.previous_owner.is_some())
    })
    .await;

    b.decline_previous_owner(map.clone()).await.unwrap();

    let owner = controls(&b).unwrap();
    assert_eq!(owner.previous_owner, None);
    assert!(
        owner.managers.is_empty(),
        "B made itself owner, so it is no longer a manager: {owner:?}"
    );
    assert_eq!(names(&owner.candidates), ["Arr Glarks"]);
    a.shutdown().await;
    b.shutdown().await;
}

#[tokio::test]
async fn a_forked_ownership_chain_freezes_owner_actions_on_every_peer() {
    let setup = Setup::new().await;
    let (a_dir, b_dir) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (a, map) = setup.owner(&a_dir).await;
    let b = setup.member(&b_dir, &a, &map).await;
    let bee = candidate(&a, "Bee Joiner");
    a.add_manager(map.clone(), bee.key.clone()).await.unwrap();

    a.fork_ownership(&map, &bee.key).await;

    for shell in [&a, &b] {
        eventually("the fork to show", || async {
            controls(shell).is_some_and(|c| c.frozen && !c.is_owner)
        })
        .await;
    }
    assert!(b.add_manager(map.clone(), bee.key.clone()).await.is_err());
    assert_eq!(
        a.leave_map(map.clone()).await.unwrap(),
        LeaveOutcome::Left,
        "nobody can change the managers any more, so leaving loses nothing"
    );
    b.shutdown().await;
}

#[tokio::test]
async fn the_owner_is_asked_before_leaving_and_can_leave_anyway() {
    let setup = Setup::new().await;
    let a_dir = tempfile::tempdir().unwrap();
    let (a, map) = setup.owner(&a_dir).await;
    let open = a.create_map("Open".into()).await.unwrap();

    let asked = a.leave_map(map.clone()).await.unwrap();

    assert_eq!(
        asked,
        LeaveOutcome::NeedsOwnerConfirmation {
            map: "Night Ops".into()
        }
    );
    assert_eq!(a.get_maps().maps.len(), 2, "nothing left yet");
    a.leave_map_anyway(map.clone()).await.unwrap();
    assert_eq!(a.get_maps().maps.len(), 1);
    assert_eq!(a.leave_map(open).await.unwrap(), LeaveOutcome::Left);
    assert!(a.get_maps().maps.is_empty());
    a.shutdown().await;
}

#[tokio::test]
async fn a_member_that_is_not_the_owner_leaves_without_being_asked() {
    let setup = Setup::new().await;
    let (a_dir, b_dir) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (a, map) = setup.owner(&a_dir).await;
    let b = setup.member(&b_dir, &a, &map).await;

    assert_eq!(b.leave_map(map.clone()).await.unwrap(), LeaveOutcome::Left);
    a.shutdown().await;
}
