//! A gated map's owner, managers and ACL in the Network menu (ADR 0018,
//! #405): shown to every member, named by their characters on the roster,
//! and edited one change at a time by the owner and managers.

use std::any::Any;
use std::future::Future;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use polarized_app::topic::{
    AclCharacter, AclEditOutcome, ActiveMapPeers, CharacterCheck, CharacterId, CheckVerdict,
    EntityName, PeersAcl, RoleMember, SwitchOutcome, UiAclEdit, UiMapId,
};
use polarized_app::{
    Clipboard, ErrorKind, Login, Network, OpenOptions, Shell, Sink, TorStatus, UiEvent,
};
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

const CEE: u64 = 2112000003;

/// A creates a gated map for CORP with ARR switched on, and waits for ARR
/// on the roster: the map's owner is named by it.
async fn owned_map(setup: &Setup, a_node: &Node) -> (Shell<Recorder>, UiMapId) {
    let a = setup.open(a_node).await;
    setup.log_in(&a, ARR, "Arr Glarks").await;
    let map = a
        .create_gated_map(
            "Night Ops".into(),
            polarized_app::topic::PolicyIds {
                corp_ids: vec![CORP],
                alliance_ids: vec![],
            },
        )
        .await
        .unwrap();
    switch_on(&a, ARR, &map).await;
    eventually("A to be named by ARR", || async {
        acl_of(&a).is_some_and(|acl| {
            acl.owner
                .is_some_and(|o| o.characters == ["Arr Glarks".to_owned()])
        })
    })
    .await;
    (a, map)
}

/// What `shell`'s Network menu shows of the active map's ACL.
fn acl_of(shell: &Shell<Recorder>) -> Option<PeersAcl> {
    shell.get_active_map_peers().gate?.acl
}

async fn edit(shell: &Shell<Recorder>, map: &UiMapId, edit: UiAclEdit) -> AclEditOutcome {
    shell.edit_acl(map.clone(), edit).await.unwrap()
}

#[tokio::test]
async fn the_owner_sees_itself_named_by_its_characters_and_an_acl_that_is_off() {
    let setup = Setup::new().await;
    let a_node = node();
    let (a, _map) = owned_map(&setup, &a_node).await;
    let acl = acl_of(&a).unwrap();
    let owner = acl.owner.clone().unwrap();
    assert_eq!(owner.key.len(), 64);
    assert!(owner.short_address.is_some());
    assert_eq!(
        acl,
        PeersAcl {
            owner: Some(RoleMember {
                characters: vec!["Arr Glarks".into()],
                you: true,
                ..owner
            }),
            // The owner's controls list them instead.
            managers: None,
            on: false,
            characters: vec![],
            max: 1000,
            full: false,
            can_edit: true,
        }
    );
    // An ungated map has no ACL to show.
    a.create_map("Open".into()).await.unwrap();
    assert_eq!(a.get_active_map_peers().gate, None);
}

#[tokio::test]
async fn a_full_acl_says_so_and_refuses_one_more() {
    let setup = Setup::new().await;
    let a_node = node();
    let (a, map) = owned_map(&setup, &a_node).await;
    let mut ids: Vec<u64> = (1..1000).collect();
    ids.push(ARR);
    a.sign_acl_fixture(&map, true, ids).await;
    a.edit_acl(
        map.clone(),
        UiAclEdit::Remove {
            character_id: CharacterId(1),
        },
    )
    .await
    .unwrap();
    assert!(!acl_of(&a).unwrap().full, "999 of 1,000");
    edit(
        &a,
        &map,
        UiAclEdit::Add {
            character_id: CharacterId(1),
        },
    )
    .await;
    assert!(acl_of(&a).unwrap().full);
    assert!(matches!(
        edit(
            &a,
            &map,
            UiAclEdit::Add {
                character_id: CharacterId(5000)
            }
        )
        .await,
        AclEditOutcome::Refused { .. }
    ));
}

#[tokio::test]
async fn the_owner_adds_characters_turns_the_acl_on_and_removes_one() {
    let setup = Setup::new().await;
    setup
        .sso
        .set_name(BEE, FakeCategory::Character, "Bee Joiner");
    let a_node = node();
    let (a, map) = owned_map(&setup, &a_node).await;

    assert_eq!(
        edit(
            &a,
            &map,
            UiAclEdit::Add {
                character_id: CharacterId(ARR)
            }
        )
        .await,
        AclEditOutcome::Signed
    );
    assert_eq!(
        edit(
            &a,
            &map,
            UiAclEdit::Add {
                character_id: CharacterId(BEE)
            }
        )
        .await,
        AclEditOutcome::Signed
    );
    assert_eq!(
        edit(&a, &map, UiAclEdit::SetOn { on: true }).await,
        AclEditOutcome::Signed
    );
    eventually("A to show BEE by name", || async {
        acl_of(&a).is_some_and(|acl| acl.characters.iter().all(|c| c.name.is_some()))
    })
    .await;
    let acl = acl_of(&a).unwrap();
    assert!(acl.on);
    assert_eq!(
        acl.characters,
        [
            AclCharacter {
                character_id: CharacterId(BEE),
                name: Some("Bee Joiner".into()),
            },
            AclCharacter {
                character_id: CharacterId(ARR),
                name: Some("Arr Glarks".into()),
            },
        ],
        "by ID"
    );

    assert_eq!(
        edit(
            &a,
            &map,
            UiAclEdit::Remove {
                character_id: CharacterId(BEE)
            }
        )
        .await,
        AclEditOutcome::Signed
    );
    let acl = acl_of(&a).unwrap();
    assert_eq!(acl.characters.len(), 1);
    assert_eq!(acl.characters[0].character_id, CharacterId(ARR));
}

#[tokio::test]
async fn an_edit_that_would_lock_the_owner_out_is_refused_with_a_reason() {
    let setup = Setup::new().await;
    let a_node = node();
    let (a, map) = owned_map(&setup, &a_node).await;

    let AclEditOutcome::Refused { reason } = edit(&a, &map, UiAclEdit::SetOn { on: true }).await
    else {
        panic!("turning it on with none of A's characters is refused");
    };
    assert!(reason.contains("none of your characters"), "{reason}");
    edit(
        &a,
        &map,
        UiAclEdit::Add {
            character_id: CharacterId(ARR),
        },
    )
    .await;
    edit(&a, &map, UiAclEdit::SetOn { on: true }).await;
    assert!(matches!(
        edit(
            &a,
            &map,
            UiAclEdit::Remove {
                character_id: CharacterId(ARR)
            }
        )
        .await,
        AclEditOutcome::Refused { .. }
    ));
    assert_eq!(acl_of(&a).unwrap().characters.len(), 1);
}

#[tokio::test]
async fn a_member_sees_the_owner_and_the_acl_but_cannot_edit_it() {
    let setup = Setup::new().await;
    let (a_node, b_node) = (node(), node());
    let (a, map) = owned_map(&setup, &a_node).await;
    edit(
        &a,
        &map,
        UiAclEdit::Add {
            character_id: CharacterId(ARR),
        },
    )
    .await;
    edit(
        &a,
        &map,
        UiAclEdit::Add {
            character_id: CharacterId(BEE),
        },
    )
    .await;
    let invite = invite(&a, &map).await;

    let b = join_with(&setup, &b_node, invite, BEE).await;
    wait_for_arrival(&b, &map).await;
    // Pushed, too: as the owner's binding and characters arrive.
    eventually("B to name the owner and show the ACL", || async {
        let pushed = b.sink().last::<ActiveMapPeers>();
        pushed.and_then(|p| p.gate?.acl).is_some_and(|acl| {
            acl.owner
                .is_some_and(|o| o.characters == ["Arr Glarks".to_owned()] && !o.you)
                && acl.characters.len() == 2
        })
    })
    .await;
    let acl = acl_of(&b).unwrap();
    assert!(!acl.can_edit);

    let AclEditOutcome::Refused { reason } = edit(
        &b,
        &map,
        UiAclEdit::Add {
            character_id: CharacterId(CEE),
        },
    )
    .await
    else {
        panic!("only the owner or a manager can edit");
    };
    assert!(reason.contains("owner or a manager"), "{reason}");
}

#[tokio::test]
async fn a_character_to_add_is_looked_up_by_exact_name_with_its_corp() {
    let setup = Setup::new().await;
    setup
        .sso
        .set_name(CORP.into(), FakeCategory::Corporation, "Night Owls");
    setup
        .sso
        .set_name(OTHER_CORP.into(), FakeCategory::Corporation, "Day Larks");
    setup
        .sso
        .set_name(BEE, FakeCategory::Character, "Bee Joiner");
    setup.sso.set_name(SCOUT, FakeCategory::Character, "Scout");
    let a_node = node();
    let (a, map) = owned_map(&setup, &a_node).await;

    assert_eq!(
        a.resolve_acl_character(map.clone(), " Bee Joiner ".into())
            .await
            .unwrap(),
        CharacterCheck {
            character_id: CharacterId(BEE),
            name: "Bee Joiner".into(),
            verdict: CheckVerdict::Passes,
            corporation: Some(EntityName {
                id: CORP,
                name: Some("Night Owls".into()),
            }),
            alliance: None,
        }
    );
    // Outside the access policy: a warning, not a refusal.
    let scout = a
        .resolve_acl_character(map.clone(), "Scout".into())
        .await
        .unwrap();
    assert_eq!(scout.verdict, CheckVerdict::NotAllowed);
    assert_eq!(
        scout.corporation.unwrap().name.as_deref(),
        Some("Day Larks")
    );

    let unknown = a
        .resolve_acl_character(map.clone(), "Nobody Here".into())
        .await
        .unwrap_err();
    assert_eq!(unknown.kind, ErrorKind::InvalidArgument);
    assert!(
        unknown.message.contains("exact name"),
        "{}",
        unknown.message
    );
    // A corporation's name isn't a character's.
    let corp = a
        .resolve_acl_character(map.clone(), "Night Owls".into())
        .await
        .unwrap_err();
    assert_eq!(corp.kind, ErrorKind::InvalidArgument);

    // Left out of ESI's answer: it couldn't be checked, but may be added.
    setup.sso.leave_out_affiliation(SCOUT);
    let left_out = a
        .resolve_acl_character(map.clone(), "Scout".into())
        .await
        .unwrap();
    assert_eq!(left_out.verdict, CheckVerdict::Unverifiable);
    assert_eq!(left_out.corporation, None);

    setup.sso.set_public_down(true);
    let down = a
        .resolve_acl_character(map, "Bee Joiner".into())
        .await
        .unwrap_err();
    assert_eq!(down.kind, ErrorKind::EsiUnreachable);
}
