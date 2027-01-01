//! Importing EVE-Scout's feed into maps (#235): on each good fetch, each
//! map takes the entries that touch it as imported connections, except a
//! gated map with no passing gate character switched on. Against a fake
//! EVE-Scout, and a fake EVE SSO and ESI for gate characters.

use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use crate::common::timeline::Timeline;
use crate::common::{eventually, invite, offline_login, open_on_network, sso_login};
use polarized_app::topic::{
    CharacterId, EveScoutImport, KeptBy, MapView, OnScreen, OpenPanel, PolicyIds, PresenceShown,
    RouteChoice, ShipShown, SwitchOutcome, UiMapId, UtcMillis,
};
use polarized_app::{Network, OpenOptions, Shell, Sink, TorStatus, UiEvent};
use polarized_esi::fake::{FakeCharacter, FakeSso, MemoryKeychain};
use polarized_eve_scout::fake::{FakeAnswer, FakeEntry, FakeEveScout};
use polarized_runtime::MemoryNetwork;
use tokio::sync::watch;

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
        let login = sso_login(&self.sso, self.keychain.clone());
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
    assert_eq!(line.eve_scout_entry.as_deref(), Some("1"));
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
    assert_eq!(view.connections[0].eve_scout_entry.as_deref(), Some("1"));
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
    assert_eq!(view.connections[0].eve_scout_entry.as_deref(), Some("1"));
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

/// D38 of #745: neither map needs a home for it.
#[tokio::test]
async fn a_character_in_thera_brings_in_its_connections_unless_its_location_is_hidden() {
    let dir = tempfile::tempdir().unwrap();
    let setup = Setup::new().await;
    let shell = setup.open(dir.path()).await;
    let map = shell.create_map("Chain".into()).await.unwrap();
    let sso = &setup.sso;
    sso.set_character(ARR, FakeCharacter::in_space(THERA));
    sso.will_log_in(ARR, "Arr Glarks");
    shell.login_character().await.unwrap();
    let shown = |location| PresenceShown {
        location,
        ship: ShipShown::WithName,
    };
    (shell.set_presence_shown(CharacterId(ARR), map.clone(), shown(false)))
        .await
        .unwrap();
    shell.poll_characters_at(now()).await;

    setup.poll_with_entry_into(&shell, J150625).await;

    let view = view_of(&shell, &map).await;
    let cards: Vec<u32> = view.systems.iter().map(|s| s.id).collect();
    assert_eq!(cards, [THERA], "it shows here all the same");
    assert!(view.connections.is_empty(), "that would give it away");

    (shell.set_presence_shown(CharacterId(ARR), map.clone(), shown(true)))
        .await
        .unwrap();
    let later = now() + polarized_eve_scout::POLL_INTERVAL;
    let entry = FakeEntry::new(1, J150625, now());
    setup.eve_scout.list(&[entry], later);
    shell.poll_eve_scout_at(later).await;

    let view = view_of(&shell, &map).await;
    assert_eq!(view.connections.len(), 1);
    assert_eq!(view.connections[0].eve_scout_entry.as_deref(), Some("1"));
    shell.shutdown().await;
}

/// D38 of #745. It shows on this member's view alone.
#[tokio::test]
async fn a_chain_with_thera_that_shows_only_for_a_picked_route_gets_no_imports() {
    const JITA: u32 = 30_000_142;
    /// Next to Jita.
    const PERIMETER: u32 = 30_000_144;
    const AMARR: u32 = 30_002_187;
    let dir = tempfile::tempdir().unwrap();
    let setup = Setup::new().await;
    let shell = setup.open(dir.path()).await;
    let map = shell.create_map("Chain".into()).await.unwrap();
    for end in [JITA, AMARR] {
        shell.connect(map.clone(), THERA, end).await.unwrap();
    }
    shell.pin_system(map.clone(), PERIMETER).await.unwrap();
    let selected = shell.select_system(map.clone(), Some(PERIMETER)).await;
    selected.unwrap();
    shell.add_private_destination(AMARR).await.unwrap();
    let on_screen = OnScreen {
        panel: None,
        route: Some(RouteChoice::Main),
    };
    shell.set_on_screen(map.clone(), on_screen).unwrap();
    shell.pick_destination(Some(AMARR)).unwrap();
    let kept = eventually("the chain with Thera", || async {
        view_of(&shell, &map).await.kept_chains.pop()
    })
    .await;
    assert_eq!((kept.systems[2], kept.by), (THERA, KeptBy::Route));

    setup.poll_with_entry_into(&shell, J150625).await;
    let view = view_of(&shell, &map).await;
    assert_eq!((view.systems.len(), view.connections.len()), (4, 2));

    // It would with an anchor.
    shell.pin_system(map.clone(), THERA).await.unwrap();
    let later = now() + polarized_eve_scout::POLL_INTERVAL;
    let entry = FakeEntry::new(1, J150625, now());
    setup.eve_scout.list(&[entry], later);
    shell.poll_eve_scout_at(later).await;
    assert_eq!(view_of(&shell, &map).await.connections.len(), 3);
    shell.shutdown().await;
}

/// D38 of #745. Arr is shown in the chain with Thera, which an open panel
/// keeps, but whether it jumped there is only known once ESI says so.
#[tokio::test]
async fn a_held_jump_into_a_chain_that_shows_without_an_anchor_gets_it_no_imports() {
    const JITA: u32 = 30_000_142;
    let setup = Setup::new().await;
    let time = Timeline::new().await;
    let options = OpenOptions {
        eve_scout: setup.eve_scout.config(),
        ..OpenOptions::default()
    };
    let shell = time.open_with(options).await;
    let map = shell.create_map("Chain".into()).await.unwrap();
    shell.add_home(map.clone(), J105443).await.unwrap();
    shell.connect(map.clone(), THERA, JITA).await.unwrap();
    time.start_log(ARR);
    time.log(ARR, "J105443");
    time.log_in(&shell, ARR, "Arr Glarks", J105443).await;
    time.run_to(&shell, 5).await;
    let on_screen = OnScreen {
        panel: Some(OpenPanel::System { system_id: THERA }),
        route: None,
    };
    shell.set_on_screen(map.clone(), on_screen).unwrap();
    time.log(ARR, "Jita");
    time.run_to(&shell, 6).await;
    let arr = &shell.get_presence().characters[0];
    assert_eq!(arr.system_id, Some(JITA));

    let connections = async || {
        let view = shell.get_active_map_view().await.unwrap().map.unwrap();
        view.connections.len()
    };
    let entry = FakeEntry::new(1, J150625, now());
    setup.eve_scout.list(std::slice::from_ref(&entry), now());
    shell.poll_eve_scout_at(now()).await;
    assert_eq!(connections().await, 1);

    (time.sso).update_character(ARR, |arr| arr.solar_system_id = JITA);
    time.run_to(&shell, 15).await;
    let later = now() + polarized_eve_scout::POLL_INTERVAL;
    setup.eve_scout.list(&[entry], later);
    shell.poll_eve_scout_at(later).await;
    assert_eq!(connections().await, 3, "the import and the way from home");
    shell.shutdown().await;
}

#[tokio::test]
async fn a_peers_character_in_thera_brings_in_its_connections() {
    let dir = tempfile::tempdir().unwrap();
    let setup = Setup::new().await;
    let network = MemoryNetwork::new();
    let login = sso_login(&setup.sso, setup.keychain.clone());
    let peer = open_on_network(&dir.path().join("peer"), &network, login).await;
    let map = peer.create_map("Chain".into()).await.unwrap();
    let (_tor, tor) = watch::channel(TorStatus::Ready);
    let options = OpenOptions {
        network: Network {
            transport: Arc::new(network.transport()),
            tor,
        },
        eve_scout: setup.eve_scout.config(),
        ..OpenOptions::default()
    };
    let ours = Shell::open_with(dir.path().join("ours"), Quiet, offline_login(), options);
    let ours = ours.await.unwrap();
    ours.join_map(invite(&peer, &map).await).await.unwrap();
    setup.sso.set_character(ARR, FakeCharacter::in_space(THERA));
    setup.sso.will_log_in(ARR, "Arr Glarks");
    peer.login_character().await.unwrap();
    peer.poll_characters_at(now()).await;
    eventually("the peer's character to show here", || async {
        let map = ours.get_active_map_view().await.ok()?.map?;
        map.systems.iter().any(|s| s.id == THERA).then_some(())
    })
    .await;

    setup.poll_with_entry_into(&ours, J150625).await;

    let view = view_of(&ours, &map).await;
    assert_eq!(view.connections.len(), 1);
    ours.shutdown().await;
    peer.shutdown().await;
}
