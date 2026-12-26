//! Auto-mapping (#46): a logged-in character's jumps, polled from a fake
//! ESI, land in every map it is switched on for, and the per-map switches on
//! the `characters` topic. A character is never switched on in a second map
//! (made a shared character) without the user confirming it once.

use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use crate::common::{Recorder, sso_login};
use polarized_app::topic::{
    self, CharacterId, MapSwitch, PresenceShown, ScanGroup, ShipShown, SignatureGroup,
    SwitchOutcome, UiMapId,
};
use polarized_app::{ErrorKind, Shell};
use polarized_esi::fake::{FakeCharacter, FakeSso, MemoryKeychain};

const ARR: u64 = 2112625428;
const SHOW_EVERYTHING: PresenceShown = PresenceShown {
    location: true,
    ship: ShipShown::WithName,
};
const JITA: u32 = 30000142;
/// A gate neighbour of Jita.
const PERIMETER: u32 = 30000144;
const J123555: u32 = 31000709;
const CAPSULE: u32 = 670;
/// Jita IV - Moon 4 - Caldari Navy Assembly Plant.
const JITA_STATION: u64 = 60003760;

struct Setup {
    sso: FakeSso,
    keychain: Arc<MemoryKeychain>,
}

impl Setup {
    async fn new() -> Self {
        Self {
            sso: FakeSso::start().await,
            keychain: Arc::new(MemoryKeychain::default()),
        }
    }

    async fn open(&self, dir: &Path) -> Shell<Recorder> {
        let login = sso_login(&self.sso, self.keychain.clone());
        Shell::open(dir, Recorder::default(), login).await.unwrap()
    }

    /// Logs Arr in, flying in space in `system`.
    async fn log_in_arr(&self, shell: &Shell<Recorder>, system: u32) {
        self.sso.set_character(ARR, FakeCharacter::in_space(system));
        self.sso.will_log_in(ARR, "Arr Glarks");
        shell.login_character().await.unwrap();
    }
}

/// The connections on `map_id`, as `(low, high)` system pairs.
async fn connections(shell: &Shell<Recorder>, map_id: &UiMapId) -> Vec<(u32, u32)> {
    shell.set_active_map(map_id.clone()).await.unwrap();
    let view = shell.get_active_map_view().await.unwrap().map.unwrap();
    view.connections.iter().map(|c| (c.a, c.b)).collect()
}

fn switches(shell: &Shell<Recorder>, id: u64) -> Vec<MapSwitch> {
    shell
        .get_characters()
        .characters
        .into_iter()
        .find(|c| c.character_id == CharacterId(id))
        .unwrap()
        .switches
}

/// Whether Arr is switched on in each map, in the maps' (name) order.
fn arr_on(shell: &Shell<Recorder>) -> Vec<bool> {
    switches(shell, ARR).iter().map(|s| s.on).collect()
}

async fn switch(shell: &Shell<Recorder>, map_id: &UiMapId, on: bool) -> SwitchOutcome {
    shell
        .set_character_switch(CharacterId(ARR), map_id.clone(), on)
        .await
        .unwrap()
}

#[tokio::test]
async fn a_jump_into_a_wormhole_lands_in_every_map_the_character_is_switched_on_for() {
    let tmp = tempfile::tempdir().unwrap();
    let setup = Setup::new().await;
    let shell = setup.open(tmp.path()).await;
    let home = shell.create_map("Home".into()).await.unwrap();
    let corp = shell.create_map("Corp".into()).await.unwrap();
    let other = shell.create_map("Other".into()).await.unwrap();
    setup.log_in_arr(&shell, JITA).await;
    shell.confirm_shared_characters().await.unwrap();
    switch(&shell, &home, true).await;
    switch(&shell, &corp, true).await;
    switch(&shell, &other, false).await;
    let start = SystemTime::now();
    shell.poll_characters_at(start).await;

    setup
        .sso
        .update_character(ARR, |p| p.solar_system_id = J123555);
    shell
        .poll_characters_at(start + Duration::from_secs(5))
        .await;

    assert_eq!(connections(&shell, &home).await, vec![(JITA, J123555)]);
    assert_eq!(connections(&shell, &corp).await, vec![(JITA, J123555)]);
    assert_eq!(connections(&shell, &other).await, vec![]);

    // Back through the same hole: still one connection.
    setup
        .sso
        .update_character(ARR, |p| p.solar_system_id = JITA);
    shell
        .poll_characters_at(start + Duration::from_secs(10))
        .await;
    assert_eq!(connections(&shell, &home).await, vec![(JITA, J123555)]);
    shell.shutdown().await;
}

/// ESI names the new system, then fails to say what Arr flies.
#[tokio::test]
async fn a_jump_is_mapped_even_if_the_ship_cannot_be_asked() {
    let tmp = tempfile::tempdir().unwrap();
    let setup = Setup::new().await;
    let shell = setup.open(tmp.path()).await;
    let home = shell.create_map("Home".into()).await.unwrap();
    setup.log_in_arr(&shell, JITA).await;
    let start = SystemTime::now();
    shell.poll_characters_at(start).await;
    shell
        .poll_characters_at(start + Duration::from_secs(25))
        .await;

    // The ship is due again at 30.
    setup
        .sso
        .update_character(ARR, |p| p.solar_system_id = J123555);
    setup.sso.fail_next_ship(ARR, 503);
    shell
        .poll_characters_at(start + Duration::from_secs(30))
        .await;

    assert_eq!(connections(&shell, &home).await, vec![(JITA, J123555)]);
    assert_eq!(
        shell.get_presence().characters[0].system_id,
        Some(J123555),
        "it moved along"
    );
    shell.shutdown().await;
}

#[tokio::test]
async fn a_gate_jump_adds_nothing() {
    let tmp = tempfile::tempdir().unwrap();
    let setup = Setup::new().await;
    let shell = setup.open(tmp.path()).await;
    let home = shell.create_map("Home".into()).await.unwrap();
    setup.log_in_arr(&shell, JITA).await;
    let start = SystemTime::now();
    shell.poll_characters_at(start).await;

    setup
        .sso
        .update_character(ARR, |p| p.solar_system_id = PERIMETER);
    shell
        .poll_characters_at(start + Duration::from_secs(5))
        .await;

    assert_eq!(connections(&shell, &home).await, vec![]);
    shell.shutdown().await;
}

#[tokio::test]
async fn a_switch_turned_off_stops_auto_mapping_and_stays_off_after_a_restart() {
    let tmp = tempfile::tempdir().unwrap();
    let setup = Setup::new().await;
    let shell = setup.open(tmp.path()).await;
    let home = shell.create_map("Home".into()).await.unwrap();
    setup.log_in_arr(&shell, JITA).await;
    assert_eq!(
        switches(&shell, ARR),
        vec![MapSwitch {
            map_id: home.clone(),
            on: true,
            presence_shown: SHOW_EVERYTHING,
            gated: false,
            check: None,
        }],
        "on by default in a map created here"
    );

    shell
        .set_character_switch(CharacterId(ARR), home.clone(), false)
        .await
        .unwrap();
    let off = vec![MapSwitch {
        map_id: home.clone(),
        on: false,
        presence_shown: SHOW_EVERYTHING,
        gated: false,
        check: None,
    }];
    let pushed = shell.sink().last::<topic::Characters>().unwrap();
    assert_eq!(pushed.characters[0].switches, off);
    shell.shutdown().await;
    drop(shell);

    let shell = setup.open(tmp.path()).await;
    assert_eq!(switches(&shell, ARR), off);
    let start = SystemTime::now();
    shell.poll_characters_at(start).await;
    setup
        .sso
        .update_character(ARR, |p| p.solar_system_id = J123555);
    shell
        .poll_characters_at(start + Duration::from_secs(5))
        .await;
    assert_eq!(connections(&shell, &home).await, vec![]);
    shell.shutdown().await;
}

#[tokio::test]
async fn logging_in_switches_a_character_on_in_the_active_map_only() {
    let tmp = tempfile::tempdir().unwrap();
    let setup = Setup::new().await;
    let shell = setup.open(tmp.path()).await;
    let corp = shell.create_map("Corp".into()).await.unwrap();
    shell.create_map("Home".into()).await.unwrap();
    shell.set_active_map(corp).await.unwrap();

    setup.log_in_arr(&shell, JITA).await;

    assert_eq!(arr_on(&shell), [true, false], "Corp, Home");
    shell.shutdown().await;
}

#[tokio::test]
async fn logging_in_again_keeps_the_switches() {
    let tmp = tempfile::tempdir().unwrap();
    let setup = Setup::new().await;
    let shell = setup.open(tmp.path()).await;
    let corp = shell.create_map("Corp".into()).await.unwrap();
    let home = shell.create_map("Home".into()).await.unwrap();
    setup.log_in_arr(&shell, JITA).await;
    shell.confirm_shared_characters().await.unwrap();
    switch(&shell, &corp, true).await;
    switch(&shell, &home, false).await;
    switch(&shell, &home, true).await;

    setup.log_in_arr(&shell, JITA).await;

    assert_eq!(arr_on(&shell), [true, true]);
    shell.shutdown().await;
}

#[tokio::test]
async fn a_new_map_starts_with_a_character_on_only_if_it_is_on_in_no_other_map() {
    let tmp = tempfile::tempdir().unwrap();
    let setup = Setup::new().await;
    let shell = setup.open(tmp.path()).await;
    let corp = shell.create_map("Corp".into()).await.unwrap();
    setup.log_in_arr(&shell, JITA).await;
    assert_eq!(arr_on(&shell), [true]);

    shell.create_map("Home".into()).await.unwrap();
    assert_eq!(arr_on(&shell), [true, false], "on in Corp already");

    switch(&shell, &corp, false).await;
    shell.create_map("Other".into()).await.unwrap();
    assert_eq!(arr_on(&shell), [false, false, true], "on nowhere else");
    shell.shutdown().await;
}

#[tokio::test]
async fn switching_a_character_on_in_a_second_map_asks_first_and_only_once() {
    let tmp = tempfile::tempdir().unwrap();
    let setup = Setup::new().await;
    let shell = setup.open(tmp.path()).await;
    shell.create_map("Corp".into()).await.unwrap();
    setup.log_in_arr(&shell, JITA).await;
    let home = shell.create_map("Home".into()).await.unwrap();
    let other = shell.create_map("Other".into()).await.unwrap();

    assert_eq!(
        switch(&shell, &home, true).await,
        SwitchOutcome::NeedsConfirmation {
            character: "Arr Glarks".into(),
            maps: vec!["Corp".into(), "Home".into()],
        }
    );
    assert_eq!(arr_on(&shell), [true, false, false], "not switched yet");

    shell.confirm_shared_characters().await.unwrap();
    assert_eq!(switch(&shell, &home, true).await, SwitchOutcome::Switched);
    assert_eq!(arr_on(&shell), [true, true, false]);
    assert_eq!(switch(&shell, &other, true).await, SwitchOutcome::Switched);
    shell.shutdown().await;
    drop(shell);

    let shell = setup.open(tmp.path()).await;
    switch(&shell, &other, false).await;
    assert_eq!(
        switch(&shell, &other, true).await,
        SwitchOutcome::Switched,
        "not asked again after a restart"
    );
    shell.shutdown().await;
}

#[tokio::test]
async fn switching_on_in_a_first_map_needs_no_confirmation() {
    let tmp = tempfile::tempdir().unwrap();
    let setup = Setup::new().await;
    let shell = setup.open(tmp.path()).await;
    let corp = shell.create_map("Corp".into()).await.unwrap();
    let home = shell.create_map("Home".into()).await.unwrap();
    setup.log_in_arr(&shell, JITA).await;
    switch(&shell, &home, false).await;

    assert_eq!(switch(&shell, &corp, true).await, SwitchOutcome::Switched);
    assert_eq!(arr_on(&shell), [true, false]);
    shell.shutdown().await;
}

#[tokio::test]
async fn switching_an_unknown_character_or_map_is_refused() {
    let tmp = tempfile::tempdir().unwrap();
    let setup = Setup::new().await;
    let shell = setup.open(tmp.path()).await;
    let home = shell.create_map("Home".into()).await.unwrap();
    setup.log_in_arr(&shell, JITA).await;

    let err = shell
        .set_character_switch(CharacterId(9), home, false)
        .await
        .unwrap_err();
    assert_eq!(err.kind, ErrorKind::UnknownCharacter);
    let err = shell
        .set_character_switch(CharacterId(ARR), UiMapId::from("00".repeat(16)), false)
        .await
        .unwrap_err();
    assert_eq!(err.kind, ErrorKind::UnknownMap);
    shell.shutdown().await;
}

#[tokio::test]
async fn going_offline_shows_on_the_characters_topic() {
    let tmp = tempfile::tempdir().unwrap();
    let setup = Setup::new().await;
    let shell = setup.open(tmp.path()).await;
    setup.log_in_arr(&shell, JITA).await;
    setup.sso.update_character(ARR, |p| p.online = false);

    shell.poll_characters_at(SystemTime::now()).await;

    let pushed = shell.sink().last::<topic::Characters>().unwrap();
    assert_eq!(pushed.characters[0].status, topic::CharacterStatus::Offline);
    shell.shutdown().await;
}

#[tokio::test]
async fn a_respawn_maps_nothing_but_the_selection_follows_it() {
    let tmp = tempfile::tempdir().unwrap();
    let setup = Setup::new().await;
    let shell = setup.open(tmp.path()).await;
    let home = shell.create_map("Home".into()).await.unwrap();
    let corp = shell.create_map("Corp".into()).await.unwrap();
    shell.add_home(home.clone(), J123555).await.unwrap();
    shell.add_home(home.clone(), JITA).await.unwrap();
    setup.log_in_arr(&shell, J123555).await;
    shell.confirm_shared_characters().await.unwrap();
    switch(&shell, &home, true).await;
    switch(&shell, &corp, true).await;
    // A wormhole out of J123555: a jump from there would resolve it.
    shell
        .add_signature(
            home.clone(),
            J123555,
            "ABC-123".into(),
            ScanGroup::Signature,
            SignatureGroup::Wormhole,
            None,
        )
        .await
        .unwrap();
    let start = SystemTime::now();
    shell.poll_characters_at(start).await;

    // A pod death: Arr wakes up in a capsule in a station in the other home.
    setup.sso.update_character(ARR, |p| {
        p.solar_system_id = JITA;
        p.station_id = Some(JITA_STATION);
        p.ship_type_id = CAPSULE;
    });
    shell
        .poll_characters_at(start + Duration::from_secs(5))
        .await;

    assert_eq!(connections(&shell, &home).await, vec![]);
    let view = shell.get_active_map_view().await.unwrap().map.unwrap();
    assert_eq!(view.selected, Some(JITA));
    assert_eq!(view.unknowns.len(), 1, "the wormhole is still unresolved");
    assert_eq!(view.prompts, vec![], "nothing asked about the respawn");
    assert_eq!(connections(&shell, &corp).await, vec![]);
    let view = shell.get_active_map_view().await.unwrap().map.unwrap();
    assert_eq!(view.systems, vec![], "no system added to Corp");

    // Undocks and jumps out through a hole: that is mapped.
    setup.sso.update_character(ARR, |p| {
        p.station_id = None;
        p.solar_system_id = J123555;
    });
    shell
        .poll_characters_at(start + Duration::from_secs(20))
        .await;
    assert_eq!(connections(&shell, &corp).await, vec![(JITA, J123555)]);
    assert_eq!(connections(&shell, &home).await, vec![(JITA, J123555)]);
    shell.shutdown().await;
}

/// S69 of #541: after a gap in polling the old system may be several jumps
/// back, so the character moves and nothing is mapped.
#[tokio::test]
async fn a_change_of_system_after_a_gap_in_polling_maps_nothing() {
    let tmp = tempfile::tempdir().unwrap();
    let setup = Setup::new().await;
    let shell = setup.open(tmp.path()).await;
    let home = shell.create_map("Home".into()).await.unwrap();
    setup.log_in_arr(&shell, JITA).await;
    let start = SystemTime::now();
    shell.poll_characters_at(start).await;

    setup
        .sso
        .update_character(ARR, |p| p.solar_system_id = J123555);
    shell
        .poll_characters_at(start + Duration::from_secs(60))
        .await;

    assert_eq!(
        shell.get_presence().characters[0].system_id,
        Some(J123555),
        "it is seen to have moved"
    );
    assert_eq!(connections(&shell, &home).await, vec![]);
    shell.shutdown().await;
}

/// S69 of #541: a docked arrival in known space is mapped only once the
/// ship, asked after it, rules out a respawn.
#[tokio::test]
async fn a_docked_arrival_is_mapped_once_the_ship_is_known() {
    let tmp = tempfile::tempdir().unwrap();
    let setup = Setup::new().await;
    let shell = setup.open(tmp.path()).await;
    let home = shell.create_map("Home".into()).await.unwrap();
    setup.log_in_arr(&shell, J123555).await;
    let start = SystemTime::now();
    // The ship is asked at 30, and cached until 35.
    for secs in [0, 27, 30] {
        shell
            .poll_characters_at(start + Duration::from_secs(secs))
            .await;
    }

    setup.sso.update_character(ARR, |p| {
        p.solar_system_id = JITA;
        p.station_id = Some(JITA_STATION);
    });
    shell
        .poll_characters_at(start + Duration::from_secs(32))
        .await;
    assert_eq!(
        shell.get_presence().characters[0].system_id,
        Some(JITA),
        "it is there already"
    );
    assert_eq!(connections(&shell, &home).await, vec![]);

    shell
        .poll_characters_at(start + Duration::from_secs(35))
        .await;
    assert_eq!(connections(&shell, &home).await, vec![(JITA, J123555)]);
    shell.shutdown().await;
}
