//! Switching a character on and off for a gated map (#191): the local check
//! against the map's policy, through its affiliation cache, then the gate
//! login, and asking before the last character is switched off. Against a
//! fake EVE SSO and ESI.

use std::any::Any;
use std::path::Path;
use std::sync::{Arc, Mutex};

use polarized_app::topic::{
    CharacterEntry, CharacterId, CheckVerdict, MapSwitch, PolicyIds, SwitchOutcome, UiMapId,
};
use polarized_app::{Login, Shell, Sink, UiEvent};
use polarized_esi::fake::{FakeSso, MemoryKeychain};

const ARR: u64 = 2112625428;
const BEE: u64 = 2112000001;
const SCOUT: u64 = 2112000002;

const CORP: u32 = 109299958;
const OTHER_CORP: u32 = 98388312;

/// Records every push, in order.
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

/// A fake EVE where Arr and Bee are in the allowed corp and the scout isn't.
struct Setup {
    sso: FakeSso,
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
            keychain: Arc::new(MemoryKeychain::default()),
        }
    }

    async fn open(&self, dir: &Path, characters: &[(u64, &str)]) -> Shell<Recorder> {
        let login = Login {
            config: self.sso.config(),
            esi: self.sso.esi_config(),
            keychain: self.keychain.clone(),
            browser: Arc::new(self.sso.browser()),
        };
        let shell = Shell::open(dir, Recorder::default(), login).await.unwrap();
        for (id, name) in characters {
            self.sso.will_log_in(*id, name);
            shell.login_character().await.unwrap();
        }
        shell
    }

    /// Runs `character`'s gate login through the fake browser.
    async fn gate_login(&self, shell: &Shell<Recorder>, character: u64, name: &str) {
        self.sso.will_log_in(character, name);
        shell
            .gate_login_character(CharacterId(character))
            .await
            .unwrap();
    }
}

fn corp_policy() -> PolicyIds {
    PolicyIds {
        corp_ids: vec![CORP],
        alliance_ids: vec![],
    }
}

fn entry(shell: &Shell<Recorder>, character: u64) -> CharacterEntry {
    shell
        .get_characters()
        .characters
        .into_iter()
        .find(|c| c.character_id == CharacterId(character))
        .unwrap()
}

fn switch(shell: &Shell<Recorder>, character: u64, map: &UiMapId) -> MapSwitch {
    entry(shell, character)
        .switches
        .into_iter()
        .find(|s| s.map_id == *map)
        .unwrap()
}

async fn gated_map(shell: &Shell<Recorder>) -> UiMapId {
    shell
        .create_gated_map("Night Ops".into(), corp_policy())
        .await
        .unwrap()
}

async fn set(shell: &Shell<Recorder>, character: u64, map: &UiMapId, on: bool) -> SwitchOutcome {
    shell
        .set_character_switch(CharacterId(character), map.clone(), on)
        .await
        .unwrap()
}

#[tokio::test]
async fn a_gated_map_s_rows_show_each_character_checked_against_its_policy() {
    let dir = tempfile::tempdir().unwrap();
    let setup = Setup::new().await;
    let shell = setup
        .open(dir.path(), &[(ARR, "Arr Glarks"), (SCOUT, "Scout")])
        .await;
    let open = shell.create_map("Chain".into()).await.unwrap();

    let map = gated_map(&shell).await;

    let arr = switch(&shell, ARR, &map);
    assert!(arr.gated);
    assert_eq!(arr.check, Some(CheckVerdict::Passes));
    assert_eq!(
        switch(&shell, SCOUT, &map).check,
        Some(CheckVerdict::NotAllowed)
    );
    let ungated = switch(&shell, ARR, &open);
    assert!(!ungated.gated);
    assert_eq!(ungated.check, None);
}

#[tokio::test]
async fn a_character_outside_the_policy_can_t_be_switched_on() {
    let dir = tempfile::tempdir().unwrap();
    let setup = Setup::new().await;
    let shell = setup.open(dir.path(), &[(SCOUT, "Scout")]).await;
    let map = gated_map(&shell).await;

    let outcome = set(&shell, SCOUT, &map, true).await;

    assert_eq!(
        outcome,
        SwitchOutcome::NotAllowed {
            character: "Scout".into(),
            map: "Night Ops".into(),
        }
    );
    assert!(!switch(&shell, SCOUT, &map).on);
}

#[tokio::test]
async fn a_character_never_checked_can_t_be_switched_on_while_esi_is_unreachable() {
    let dir = tempfile::tempdir().unwrap();
    let setup = Setup::new().await;
    let shell = setup.open(dir.path(), &[(ARR, "Arr Glarks")]).await;
    setup.sso.set_public_down(true);
    let map = gated_map(&shell).await;

    let outcome = set(&shell, ARR, &map, true).await;

    assert_eq!(
        outcome,
        SwitchOutcome::Unverifiable {
            character: "Arr Glarks".into(),
            map: "Night Ops".into(),
        }
    );
    assert!(!switch(&shell, ARR, &map).on);
    assert_eq!(
        switch(&shell, ARR, &map).check,
        Some(CheckVerdict::Unverifiable)
    );
}

#[tokio::test]
async fn the_check_rests_on_the_map_s_cache_while_esi_is_unreachable() {
    let dir = tempfile::tempdir().unwrap();
    let setup = Setup::new().await;
    let shell = setup.open(dir.path(), &[(ARR, "Arr Glarks")]).await;
    let map = gated_map(&shell).await;
    setup.gate_login(&shell, ARR, "Arr Glarks").await;
    setup.sso.set_public_down(true);

    let outcome = set(&shell, ARR, &map, true).await;

    assert_eq!(outcome, SwitchOutcome::Switched);
    assert!(switch(&shell, ARR, &map).on);
}

#[tokio::test]
async fn a_passing_character_needs_its_gate_login_before_it_is_switched_on() {
    let dir = tempfile::tempdir().unwrap();
    let setup = Setup::new().await;
    let shell = setup.open(dir.path(), &[(ARR, "Arr Glarks")]).await;
    let map = gated_map(&shell).await;
    assert!(!entry(&shell, ARR).gate_login);

    let first = set(&shell, ARR, &map, true).await;
    assert_eq!(
        first,
        SwitchOutcome::NeedsGateLogin {
            character: "Arr Glarks".into(),
            map: "Night Ops".into(),
        }
    );
    assert!(!switch(&shell, ARR, &map).on);

    setup.gate_login(&shell, ARR, "Arr Glarks").await;
    assert!(entry(&shell, ARR).gate_login);
    let second = set(&shell, ARR, &map, true).await;

    assert_eq!(second, SwitchOutcome::Switched);
    assert!(switch(&shell, ARR, &map).on);
}

#[tokio::test]
async fn a_gate_login_is_remembered_across_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    let setup = Setup::new().await;
    {
        let shell = setup.open(dir.path(), &[(ARR, "Arr Glarks")]).await;
        let map = gated_map(&shell).await;
        setup.gate_login(&shell, ARR, "Arr Glarks").await;
        set(&shell, ARR, &map, true).await;
        shell.shutdown().await;
    }

    let shell = setup.open(dir.path(), &[]).await;
    shell.check_characters().await;

    assert!(entry(&shell, ARR).gate_login);
}

#[tokio::test]
async fn sharing_a_character_into_a_gated_map_asks_first_then_needs_its_gate_login() {
    let dir = tempfile::tempdir().unwrap();
    let setup = Setup::new().await;
    let shell = setup.open(dir.path(), &[(ARR, "Arr Glarks")]).await;
    shell.create_map("Chain".into()).await.unwrap();
    let map = gated_map(&shell).await;

    let asked = set(&shell, ARR, &map, true).await;
    assert!(matches!(asked, SwitchOutcome::NeedsConfirmation { .. }));
    shell.confirm_shared_characters().await.unwrap();
    let then = set(&shell, ARR, &map, true).await;

    assert!(matches!(then, SwitchOutcome::NeedsGateLogin { .. }));
}

#[tokio::test]
async fn switching_off_the_last_character_on_a_gated_map_asks_first() {
    let dir = tempfile::tempdir().unwrap();
    let setup = Setup::new().await;
    let shell = setup.open(dir.path(), &[(ARR, "Arr Glarks")]).await;
    let map = gated_map(&shell).await;
    setup.gate_login(&shell, ARR, "Arr Glarks").await;
    set(&shell, ARR, &map, true).await;

    let asked = set(&shell, ARR, &map, false).await;
    assert_eq!(
        asked,
        SwitchOutcome::NeedsLastOffConfirmation {
            character: "Arr Glarks".into(),
            map: "Night Ops".into(),
        }
    );
    assert!(switch(&shell, ARR, &map).on);

    let confirmed = shell
        .switch_off_last_character(CharacterId(ARR), map.clone())
        .await
        .unwrap();
    assert_eq!(confirmed, SwitchOutcome::Switched);
    assert!(!switch(&shell, ARR, &map).on);
}

#[tokio::test]
async fn switching_off_one_of_two_characters_doesn_t_ask() {
    let dir = tempfile::tempdir().unwrap();
    let setup = Setup::new().await;
    let shell = setup
        .open(dir.path(), &[(ARR, "Arr Glarks"), (BEE, "Bee")])
        .await;
    let map = gated_map(&shell).await;
    for (id, name) in [(ARR, "Arr Glarks"), (BEE, "Bee")] {
        setup.gate_login(&shell, id, name).await;
        assert_eq!(set(&shell, id, &map, true).await, SwitchOutcome::Switched);
    }

    let outcome = set(&shell, ARR, &map, false).await;

    assert_eq!(outcome, SwitchOutcome::Switched);
    assert!(!switch(&shell, ARR, &map).on);
}

#[tokio::test]
async fn a_gated_map_with_no_character_on_is_flagged() {
    let dir = tempfile::tempdir().unwrap();
    let setup = Setup::new().await;
    let shell = setup.open(dir.path(), &[(ARR, "Arr Glarks")]).await;
    shell.create_map("Chain".into()).await.unwrap();
    let map = gated_map(&shell).await;
    assert_eq!(
        shell.get_characters().gated_maps_without_character,
        vec![map.clone()]
    );

    setup.gate_login(&shell, ARR, "Arr Glarks").await;
    shell.confirm_shared_characters().await.unwrap();
    set(&shell, ARR, &map, true).await;

    assert!(
        shell
            .get_characters()
            .gated_maps_without_character
            .is_empty()
    );
}

#[tokio::test]
async fn a_character_logging_in_is_never_switched_on_in_a_gated_map_unchecked() {
    let dir = tempfile::tempdir().unwrap();
    let setup = Setup::new().await;
    let shell = setup.open(dir.path(), &[(ARR, "Arr Glarks")]).await;
    let open = shell.create_map("Chain".into()).await.unwrap();
    // The gated map is now the active one.
    let map = gated_map(&shell).await;

    setup.sso.will_log_in(BEE, "Bee");
    shell.login_character().await.unwrap();

    assert!(!switch(&shell, BEE, &map).on, "not without its check");
    assert!(
        switch(&shell, BEE, &open).on,
        "on in the ungated map instead"
    );
}

#[tokio::test]
async fn a_character_not_on_the_map_s_acl_can_t_be_switched_on() {
    let dir = tempfile::tempdir().unwrap();
    let setup = Setup::new().await;
    let shell = setup
        .open(dir.path(), &[(ARR, "Arr Glarks"), (BEE, "Bee")])
        .await;
    let map = gated_map(&shell).await;
    for (id, name) in [(ARR, "Arr Glarks"), (BEE, "Bee")] {
        setup.gate_login(&shell, id, name).await;
    }
    // Bee is in the allowed corp, but the ACL lists only Arr.
    shell.sign_acl_fixture(&map, true, vec![ARR]).await;

    let outcome = set(&shell, BEE, &map, true).await;

    assert_eq!(
        outcome,
        SwitchOutcome::NotOnAcl {
            character: "Bee".into(),
            map: "Night Ops".into(),
            reason: "Not on this map's ACL; ask a manager to add it.".into(),
        }
    );
    assert!(!switch(&shell, BEE, &map).on);
    assert_eq!(set(&shell, ARR, &map, true).await, SwitchOutcome::Switched);

    // With the ACL off, the policy alone decides.
    shell.sign_acl_fixture(&map, false, vec![ARR]).await;
    assert_eq!(set(&shell, BEE, &map, true).await, SwitchOutcome::Switched);
}
