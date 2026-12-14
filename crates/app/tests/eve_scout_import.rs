//! Importing EVE-Scout's feed into maps (#235): on each good fetch, each
//! map takes the entries that touch it as imported connections, except a
//! gated map with no passing gate character switched on. Against a fake
//! EVE-Scout, and a fake EVE SSO and ESI for gate characters.

use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use polarized_app::topic::{CharacterId, MapView, PolicyIds, SwitchOutcome, UiMapId};
use polarized_app::{Login, OpenOptions, Shell, Sink, UiEvent};
use polarized_esi::fake::{FakeSso, MemoryKeychain};
use polarized_eve_scout::fake::{FakeEntry, FakeEveScout};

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
