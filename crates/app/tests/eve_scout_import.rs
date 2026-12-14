//! Importing EVE-Scout's feed into maps (#235): on each good fetch, each
//! map takes the entries that touch it as imported connections, except a
//! gated map with no passing gate character switched on. Against a fake
//! EVE-Scout, and a fake EVE SSO and ESI for gate characters.

use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use polarized_app::topic::{
    CharacterId, EveScoutImport, MapView, PolicyIds, SwitchOutcome, UiMapId, UtcMillis,
};
use polarized_app::{Login, OpenOptions, Shell, Sink, UiEvent};
use polarized_esi::fake::{FakeSso, MemoryKeychain};
use polarized_eve_scout::fake::{FakeAnswer, FakeEntry, FakeEveScout};

/// J150625, a C4.
const J150625: u32 = 31_001_827;
/// J105443, a C1.
const J105443: u32 = 31_000_007;
const THERA: u32 = 31_000_005;

const ARR: u64 = 2112625428;
const CORP: u32 = 109299958;

/// Keeps nothing: these tests read state through commands.
struct Quiet;

impl Sink for Quiet {
    fn emit<E: UiEvent>(&self, _: &E) {}
}

struct Setup {
    sso: FakeSso,
    eve_scout: FakeEveScout,
    keychain: Arc<MemoryKeychain>,
}

impl Setup {
    async fn new() -> Self {
        let sso = FakeSso::start().await;
        sso.set_affiliation(ARR, CORP, None);
        Self {
            sso,
            eve_scout: FakeEveScout::start().await,
            keychain: Arc::new(MemoryKeychain::default()),
        }
    }

    async fn open(&self, dir: &Path) -> Shell<Quiet> {
        let login = Login {
            config: self.sso.config(),
            esi: self.sso.esi_config(),
            keychain: self.keychain.clone(),
            browser: Arc::new(self.sso.browser()),
        };
        let options = OpenOptions {
            eve_scout: self.eve_scout.config(),
            ..OpenOptions::default()
        };
        Shell::open_with(dir, Quiet, login, options).await.unwrap()
    }

    /// Lists one entry from Thera into `far`, and polls.
    async fn poll_with_entry_into(&self, shell: &Shell<Quiet>, far: u32) {
        let at = now();
        self.eve_scout.list(&[FakeEntry::new(1, far, at)], at);
        shell.poll_eve_scout_at(at).await;
    }
}

fn now() -> SystemTime {
    let secs = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    SystemTime::UNIX_EPOCH + Duration::from_secs(secs)
}

async fn view_of(shell: &Shell<Quiet>, map: &UiMapId) -> MapView {
    shell.set_active_map(map.clone()).await.unwrap();
    shell.get_active_map_view().await.unwrap().map.unwrap()
}

fn gated_policy() -> PolicyIds {
    PolicyIds {
        corp_ids: vec![CORP],
        alliance_ids: vec![],
    }
}

#[tokio::test]
async fn a_good_fetch_imports_the_entries_that_touch_a_map() {
    let dir = tempfile::tempdir().unwrap();
    let setup = Setup::new().await;
    let shell = setup.open(dir.path()).await;
    let touched = shell.create_map("Home".into()).await.unwrap();
    shell.add_home(touched.clone(), J150625).await.unwrap();
    let elsewhere = shell.create_map("Elsewhere".into()).await.unwrap();
    shell.add_home(elsewhere.clone(), J105443).await.unwrap();

    setup.poll_with_entry_into(&shell, J150625).await;

    let view = view_of(&shell, &touched).await;
    assert_eq!(view.connections.len(), 1);
    let line = &view.connections[0];
    assert_eq!((line.a, line.b), (THERA, J150625));
    assert_eq!(line.source.as_deref(), Some("eve-scout/1"));
    assert!(view_of(&shell, &elsewhere).await.connections.is_empty());
    shell.shutdown().await;
}

#[tokio::test]
async fn a_gated_map_takes_imports_only_with_a_passing_gate_character_on() {
    let dir = tempfile::tempdir().unwrap();
    let setup = Setup::new().await;
    let shell = setup.open(dir.path()).await;
    setup.sso.will_log_in(ARR, "Arr Glarks");
    shell.login_character().await.unwrap();
    let map = shell
        .create_gated_map("Night Ops".into(), gated_policy())
        .await
        .unwrap();
    shell.add_home(map.clone(), J150625).await.unwrap();

    setup.poll_with_entry_into(&shell, J150625).await;
    assert!(
        view_of(&shell, &map).await.connections.is_empty(),
        "no gate character is switched on"
    );

    setup.sso.will_log_in(ARR, "Arr Glarks");
    shell.gate_login_character(CharacterId(ARR)).await.unwrap();
    let switched = shell
        .set_character_switch(CharacterId(ARR), map.clone(), true)
        .await
        .unwrap();
    assert_eq!(switched, SwitchOutcome::Switched);
    let later = now() + polarized_eve_scout::POLL_INTERVAL;
    setup
        .eve_scout
        .list(&[FakeEntry::new(1, J150625, now())], later);
    shell.poll_eve_scout_at(later).await;

    let view = view_of(&shell, &map).await;
    assert_eq!(view.connections.len(), 1);
    assert_eq!(view.connections[0].source.as_deref(), Some("eve-scout/1"));
    shell.shutdown().await;
}

#[tokio::test]
async fn no_fetch_while_only_gated_maps_this_member_may_not_import_into_are_on() {
    let dir = tempfile::tempdir().unwrap();
    let setup = Setup::new().await;
    let shell = setup.open(dir.path()).await;
    setup.sso.will_log_in(ARR, "Arr Glarks");
    shell.login_character().await.unwrap();
    let map = shell
        .create_gated_map("Night Ops".into(), gated_policy())
        .await
        .unwrap();
    shell.add_home(map.clone(), J150625).await.unwrap();

    setup.poll_with_entry_into(&shell, J150625).await;

    assert!(
        setup.eve_scout.requests().is_empty(),
        "no gate character is switched on"
    );
    shell.shutdown().await;
}

/// A shell with a map whose home is J150625, and one import from Thera
/// into it, fetched at `at`.
async fn imported(setup: &Setup, dir: &Path, at: SystemTime) -> (Shell<Quiet>, UiMapId) {
    let shell = setup.open(dir).await;
    let map = shell.create_map("Home".into()).await.unwrap();
    shell.add_home(map.clone(), J150625).await.unwrap();
    setup.eve_scout.list(&[FakeEntry::new(1, J150625, at)], at);
    shell.poll_eve_scout_at(at).await;
    assert_eq!(view_of(&shell, &map).await.connections.len(), 1);
    (shell, map)
}

const HOUR: Duration = Duration::from_secs(3600);

#[tokio::test]
async fn an_expired_import_is_retired_by_the_clock_after_time_offline_with_no_fetch() {
    let dir = tempfile::tempdir().unwrap();
    let setup = Setup::new().await;
    let at = now();
    let (shell, map) = imported(&setup, dir.path(), at).await;
    shell.shutdown().await;
    // Two days offline, then the map loads, before any fetch.
    let shell = setup.open(dir.path()).await;
    let fetches = setup.eve_scout.requests().len();

    shell.retire_eve_scout_at(at + 48 * HOUR).await;

    assert!(view_of(&shell, &map).await.connections.is_empty());
    assert_eq!(setup.eve_scout.requests().len(), fetches, "no fetch");
    shell.shutdown().await;
}

#[tokio::test]
async fn an_import_missing_from_a_newer_copy_is_retired() {
    let dir = tempfile::tempdir().unwrap();
    let setup = Setup::new().await;
    let at = now();
    let (shell, map) = imported(&setup, dir.path(), at).await;

    let later = at + polarized_eve_scout::POLL_INTERVAL;
    setup
        .eve_scout
        .list(&[FakeEntry::new(2, J105443, at)], later);
    shell.poll_eve_scout_at(later).await;

    assert!(view_of(&shell, &map).await.connections.is_empty());
    // A stale copy that still lists it doesn't bring it back.
    let stale = later + polarized_eve_scout::POLL_INTERVAL;
    setup.eve_scout.list(&[FakeEntry::new(1, J150625, at)], at);
    shell.poll_eve_scout_at(stale).await;
    assert!(view_of(&shell, &map).await.connections.is_empty());
    shell.shutdown().await;
}

#[tokio::test]
async fn a_run_of_failed_polls_retires_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let setup = Setup::new().await;
    let at = now();
    let (shell, map) = imported(&setup, dir.path(), at).await;

    setup.eve_scout.list(&[], at + HOUR);
    for poll in 1..=4 {
        shell
            .poll_eve_scout_at(at + polarized_eve_scout::POLL_INTERVAL * poll)
            .await;
    }
    setup.eve_scout.answer(FakeAnswer::Status(503));
    shell.poll_eve_scout_at(at + 2 * HOUR).await;

    assert_eq!(view_of(&shell, &map).await.connections.len(), 1);
    shell.shutdown().await;
}

#[tokio::test]
async fn a_new_map_has_the_import_on_with_no_change_time() {
    let dir = tempfile::tempdir().unwrap();
    let setup = Setup::new().await;
    let shell = setup.open(dir.path()).await;
    let map = shell.create_map("Home".into()).await.unwrap();

    let view = view_of(&shell, &map).await;

    assert_eq!(
        view.eve_scout_import,
        EveScoutImport {
            on: true,
            changed_at: None
        }
    );
    shell.shutdown().await;
}

#[tokio::test]
async fn turning_the_import_off_retires_it_and_on_again_restores_it() {
    let dir = tempfile::tempdir().unwrap();
    let setup = Setup::new().await;
    let at = now();
    let (shell, map) = imported(&setup, dir.path(), at).await;

    shell
        .set_eve_scout_import(map.clone(), false)
        .await
        .unwrap();

    let view = view_of(&shell, &map).await;
    assert!(view.connections.is_empty(), "retired at once");
    assert!(!view.eve_scout_import.on);
    let changed_at = view.eve_scout_import.changed_at.expect("a change time");
    assert!(changed_at >= UtcMillis::from(at));

    shell.set_eve_scout_import(map.clone(), true).await.unwrap();
    let later = at + polarized_eve_scout::POLL_INTERVAL;
    setup
        .eve_scout
        .list(&[FakeEntry::new(1, J150625, at)], later);
    shell.poll_eve_scout_at(later).await;

    let view = view_of(&shell, &map).await;
    assert!(view.eve_scout_import.on);
    assert_eq!(view.connections.len(), 1, "restored: still listed");
    assert_eq!(view.connections[0].source.as_deref(), Some("eve-scout/1"));
    shell.shutdown().await;
}

#[tokio::test]
async fn an_import_whose_entry_is_listed_but_skipped_is_not_retired_by_absence() {
    let dir = tempfile::tempdir().unwrap();
    let setup = Setup::new().await;
    let at = now();
    let (shell, map) = imported(&setup, dir.path(), at).await;

    // A scout's typo in the far signature: the newer copy still lists the
    // entry, but skips it.
    let mut typo = FakeEntry::new(1, J150625, at);
    typo.in_signature = "XYZ-1".into();
    let later = at + polarized_eve_scout::POLL_INTERVAL;
    setup.eve_scout.list(&[typo], later);
    shell.poll_eve_scout_at(later).await;

    assert_eq!(view_of(&shell, &map).await.connections.len(), 1);
    shell.shutdown().await;
}
