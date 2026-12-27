//! Switching a character on and off for a gated map (#191): the local check
//! against the map's policy, through its affiliation cache, then whether its
//! login can prove it to the map's members, and asking before the last character is switched off. Against a
//! fake EVE SSO and ESI.

use std::path::Path;
use std::sync::Arc;

use crate::common::{Recorder, sso_login};
use polarized_app::Shell;
use polarized_app::topic::{
    CharacterEntry, CharacterId, CharacterStatus, CheckVerdict, MapSwitch, PolicyIds,
    SwitchOutcome, UiMapId,
};
use polarized_esi::Keychain;
use polarized_esi::fake::{FakeSso, MemoryKeychain};

const ARR: u64 = 2112625428;
const BEE: u64 = 2112000001;
const SCOUT: u64 = 2112000002;

const CORP: u32 = 109299958;
const OTHER_CORP: u32 = 98388312;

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
        let login = sso_login(&self.sso, self.keychain.clone());
        let shell = Shell::open(dir, Recorder::default(), login).await.unwrap();
        for (id, name) in characters {
            self.sso.will_log_in(*id, name);
            shell.login_character().await.unwrap();
        }
        shell
    }

    /// Logs `character` in as before the app asked for `publicData`.
    async fn log_in_as_before(&self, shell: &Shell<Recorder>, character: u64, name: &str) {
        let location_scopes = [
            "esi-location.read_location.v1",
            "esi-location.read_ship_type.v1",
            "esi-location.read_online.v1",
        ];
        self.sso
            .will_log_in_with_only(character, name, &location_scopes);
        shell.login_character().await.unwrap();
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
    setup.sso.set_public_down(true);

    let outcome = set(&shell, ARR, &map, true).await;

    assert_eq!(outcome, SwitchOutcome::Switched);
    assert!(switch(&shell, ARR, &map).on);
}

#[tokio::test]
async fn a_passing_character_is_switched_on_with_no_other_login() {
    let dir = tempfile::tempdir().unwrap();
    let setup = Setup::new().await;
    let shell = setup.open(dir.path(), &[(ARR, "Arr Glarks")]).await;
    let map = gated_map(&shell).await;

    let outcome = set(&shell, ARR, &map, true).await;

    assert_eq!(outcome, SwitchOutcome::Switched);
    assert!(switch(&shell, ARR, &map).on);
    assert!(!entry(&shell, ARR).needs_login_for_gating);
    assert_eq!(setup.sso.opened_urls().len(), 1, "only the first login");
}

#[tokio::test]
async fn a_character_with_an_older_login_logs_in_once_more_to_be_switched_on() {
    let dir = tempfile::tempdir().unwrap();
    let setup = Setup::new().await;
    let shell = setup.open(dir.path(), &[]).await;
    setup.log_in_as_before(&shell, ARR, "Arr Glarks").await;
    let map = gated_map(&shell).await;

    let first = set(&shell, ARR, &map, true).await;

    assert_eq!(
        first,
        SwitchOutcome::NeedsLogin {
            character: "Arr Glarks".into(),
            map: "Night Ops".into(),
        }
    );
    assert!(!switch(&shell, ARR, &map).on);
    let arr = entry(&shell, ARR);
    assert_eq!(arr.status, CharacterStatus::Ok, "tracked as before");
    assert!(!arr.needs_login_for_gating, "it isn't on for a gated map");

    setup.sso.will_log_in(ARR, "Arr Glarks");
    shell.login_character().await.unwrap();
    let second = set(&shell, ARR, &map, true).await;

    assert_eq!(second, SwitchOutcome::Switched);
    assert!(switch(&shell, ARR, &map).on);
}

#[tokio::test]
async fn a_character_with_a_gate_login_keeps_using_it_with_no_new_login() {
    let dir = tempfile::tempdir().unwrap();
    let setup = Setup::new().await;
    let shell = setup.open(dir.path(), &[]).await;
    setup.log_in_as_before(&shell, ARR, "Arr Glarks").await;
    let gate_login = setup.sso.issue_earlier_login(ARR, "Arr Glarks", &[]);
    setup.keychain.save_gate(ARR, &gate_login).unwrap();
    let map = gated_map(&shell).await;

    let outcome = set(&shell, ARR, &map, true).await;

    assert_eq!(outcome, SwitchOutcome::Switched);
    shell.shutdown().await;
    drop(shell);
    let shell = setup.open(dir.path(), &[]).await;
    shell.check_characters().await;
    assert!(switch(&shell, ARR, &map).on);
    assert!(!entry(&shell, ARR).needs_login_for_gating);
}

#[tokio::test]
async fn a_character_left_with_an_older_login_is_flagged_until_it_logs_in_again() {
    let dir = tempfile::tempdir().unwrap();
    let setup = Setup::new().await;
    let map = {
        let shell = setup.open(dir.path(), &[]).await;
        setup.log_in_as_before(&shell, ARR, "Arr Glarks").await;
        let gate_login = setup.sso.issue_earlier_login(ARR, "Arr Glarks", &[]);
        setup.keychain.save_gate(ARR, &gate_login).unwrap();
        let map = gated_map(&shell).await;
        set(&shell, ARR, &map, true).await;
        shell.shutdown().await;
        map
    };
    // Its gate login goes, as when it was found revoked.
    setup.keychain.delete_gate(ARR).unwrap();

    let shell = setup.open(dir.path(), &[]).await;
    shell.check_characters().await;

    let arr = entry(&shell, ARR);
    assert!(arr.needs_login_for_gating);
    assert_eq!(arr.status, CharacterStatus::Ok);
    assert!(switch(&shell, ARR, &map).on, "it stays switched on");

    setup.sso.will_log_in(ARR, "Arr Glarks");
    shell.login_character().await.unwrap();
    assert!(!entry(&shell, ARR).needs_login_for_gating);
}

#[tokio::test]
async fn a_revoked_login_is_one_problem_not_two() {
    let dir = tempfile::tempdir().unwrap();
    let setup = Setup::new().await;
    {
        let shell = setup.open(dir.path(), &[(ARR, "Arr Glarks")]).await;
        let map = gated_map(&shell).await;
        set(&shell, ARR, &map, true).await;
        shell.shutdown().await;
    }
    setup.sso.revoke(ARR);

    let shell = setup.open(dir.path(), &[]).await;
    shell.check_characters().await;

    let arr = entry(&shell, ARR);
    assert_eq!(arr.status, CharacterStatus::TokenExpired);
    assert!(!arr.needs_login_for_gating, "its status says it already");
}

#[tokio::test]
async fn sharing_a_character_into_a_gated_map_asks_first_then_checks_its_login() {
    let dir = tempfile::tempdir().unwrap();
    let setup = Setup::new().await;
    let shell = setup.open(dir.path(), &[]).await;
    setup.log_in_as_before(&shell, ARR, "Arr Glarks").await;
    shell.create_map("Chain".into()).await.unwrap();
    let map = gated_map(&shell).await;

    let asked = set(&shell, ARR, &map, true).await;
    assert!(matches!(asked, SwitchOutcome::NeedsConfirmation { .. }));
    shell.confirm_shared_characters().await.unwrap();
    let then = set(&shell, ARR, &map, true).await;

    assert!(matches!(then, SwitchOutcome::NeedsLogin { .. }));
}

#[tokio::test]
async fn switching_off_the_last_character_on_a_gated_map_asks_first() {
    let dir = tempfile::tempdir().unwrap();
    let setup = Setup::new().await;
    let shell = setup.open(dir.path(), &[(ARR, "Arr Glarks")]).await;
    let map = gated_map(&shell).await;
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
    for id in [ARR, BEE] {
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
