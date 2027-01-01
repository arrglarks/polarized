//! Scans pasted while a character's jump is held and its new system isn't on
//! the map (section 7 of #541). S, P and X numbers are those of #541.

use std::sync::Arc;
use std::time::Duration;

use crate::common::timeline::Timeline;
use crate::common::{FakeClipboard, Recorder, eventually, invite, offline_login, open_on_network};
use polarized_app::topic::{CharacterId, MapView, Notice, UiMapId};
use polarized_app::{Clipboard, Network, OpenOptions, Shell, TorStatus};
use polarized_eve_logs::fake::FakeLog;
use polarized_runtime::MemoryNetwork;
use tokio::sync::watch;

const ARR: u64 = 2112625428;
const BEE: u64 = 2112625429;
const J105443: u32 = 31000007;
const J123555: u32 = 31000709;
const THERA: u32 = 31000005;
const JITA: u32 = 30000142;
/// Jita IV - Moon 4 - Caldari Navy Assembly Plant.
const JITA_STATION: u64 = 60003760;
/// Thera XII - The Sanctuary Institute of Paleocybernetics.
const THERA_STATION: u64 = 60015148;
const CAPSULE: u32 = 670;

const SCAN: &str = "ABC-123\tCosmic Signature\tWormhole\tUnstable Wormhole\t100.0%\t4.21 AU\n\
DEF-456\tCosmic Signature\t\t\t12.5%\t18.04 AU\n";

/// `SCAN` without DEF-456.
const SMALLER_SCAN: &str =
    "ABC-123\tCosmic Signature\tWormhole\tUnstable Wormhole\t100.0%\t4.21 AU\n";

/// The timeline, and a network for a second member.
struct Setup {
    time: Timeline,
    network: MemoryNetwork,
}

impl Setup {
    async fn new() -> Self {
        Self {
            time: Timeline::new().await,
            network: MemoryNetwork::new(),
        }
    }

    async fn open(&self) -> Shell<Recorder> {
        let (_, tor) = watch::channel(TorStatus::Ready);
        let network = Network {
            transport: Arc::new(self.network.transport()),
            tor,
        };
        let options = OpenOptions {
            network,
            ..OpenOptions::default()
        };
        self.time.open_with(options).await
    }

    /// An installation with the map "Home", whose home is J123555, where Arr
    /// is by ESI and by its log, at 5 s.
    async fn arr_at_home(&self) -> (Shell<Recorder>, UiMapId) {
        let time = &self.time;
        let shell = self.open().await;
        let home = shell.create_map("Home".into()).await.unwrap();
        shell.add_home(home.clone(), J123555).await.unwrap();
        time.start_log(ARR);
        time.log(ARR, "J123555");
        time.log_in(&shell, ARR, "Arr", J123555).await;
        time.run_to(&shell, 5).await;
        assert_eq!(view(&shell).await.selected, Some(J123555));
        (shell, home)
    }

    /// [`arr_at_home`](Self::arr_at_home) a second after Arr's log named
    /// Jita, which isn't on the map: its jump is held.
    async fn arr_held(&self) -> (Shell<Recorder>, UiMapId) {
        let (shell, home) = self.arr_at_home().await;
        self.time.log(ARR, "Jita");
        self.time.run_to(&shell, 6).await;
        (shell, home)
    }
}

/// What the active map shows.
async fn view(shell: &Shell<Recorder>) -> MapView {
    shell.get_active_map_view().await.unwrap().map.unwrap()
}

/// The system Arr is shown in on the active map.
fn arr_is_in(shell: &Shell<Recorder>) -> Option<u32> {
    let characters = shell.get_presence().characters;
    let arr = characters.into_iter().find(|c| c.character_id.0 == ARR)?;
    arr.system_id
}

/// The IDs of the signatures of `system` on the active map; `None` if it
/// isn't on the map.
async fn sig_ids(shell: &Shell<Recorder>, system: u32) -> Option<Vec<String>> {
    let card = view(shell)
        .await
        .systems
        .into_iter()
        .find(|s| s.id == system)?;
    Some(card.signatures.into_iter().map(|s| s.sig_id).collect())
}

/// Ctrl+V of `text` while the UI has `selected` selected.
async fn ctrl_v(shell: &Shell<Recorder>, map: &UiMapId, selected: u32, text: &str) {
    shell
        .paste_scan(map.clone(), Some(selected), text.into())
        .await
        .unwrap();
}

fn notices(shell: &Shell<Recorder>) -> Vec<Notice> {
    shell.sink().all::<Notice>()
}

/// Waits until there are `count` notices, and returns them.
async fn notices_reach(shell: &Shell<Recorder>, count: usize) -> Vec<Notice> {
    eventually(&format!("{count} notices"), || async {
        let notices = notices(shell);
        (notices.len() >= count).then_some(notices)
    })
    .await
}

/// "Scan waiting: checking how Arr got to Jita."
fn waiting() -> Notice {
    Notice::PasteWaiting {
        character: "Arr".into(),
        system_name: "Jita".into(),
    }
}

/// "Scan pasted into Jita: …".
fn accepted(map: &UiMapId, added: u32, missing: &[&str]) -> Notice {
    Notice::PasteAccepted {
        map_id: map.clone(),
        system_id: JITA,
        system_name: "Jita".into(),
        added,
        updated: 0,
        missing: missing.iter().map(|&id| id.into()).collect(),
    }
}

/// "Scan ignored: `reason`".
fn ignored(reason: &str) -> Notice {
    let reason = reason.into();
    Notice::PasteIgnored { reason }
}

/// S84 (P1, P2), by Ctrl+V.
#[tokio::test]
async fn a_scan_pasted_during_a_held_jump_goes_into_its_new_system_once_mapped() {
    let setup = Setup::new().await;
    let time = &setup.time;
    let (shell, home) = setup.arr_held().await;

    ctrl_v(&shell, &home, J123555, SCAN).await;
    time.run_to(&shell, 12).await;
    assert_eq!(notices(&shell), [waiting()]);
    assert_eq!(sig_ids(&shell, J123555).await, Some(vec![]));

    time.sso
        .update_character(ARR, |arr| arr.solar_system_id = JITA);
    time.run_to(&shell, 18).await;

    let told = notices_reach(&shell, 2).await;
    assert_eq!(told, [waiting(), accepted(&home, 2, &[])]);
    let ids = sig_ids(&shell, JITA).await.unwrap();
    assert_eq!(ids, ["ABC-123", "DEF-456"]);
    assert_eq!(sig_ids(&shell, J123555).await, Some(vec![]));
    shell.shutdown().await;
}

/// S84 with S99 (C8): the hold outlasts the log, and so does the scan.
#[tokio::test]
async fn a_scan_still_waits_when_reading_the_logs_is_switched_off() {
    let setup = Setup::new().await;
    let time = &setup.time;
    let (shell, home) = setup.arr_held().await;
    ctrl_v(&shell, &home, J123555, SCAN).await;

    shell.set_log_reading(false).await.unwrap();
    time.run_to(&shell, 12).await;
    assert_eq!(notices(&shell), [waiting()]);
    time.sso
        .update_character(ARR, |arr| arr.solar_system_id = JITA);
    time.run_to(&shell, 18).await;

    let told = notices_reach(&shell, 2).await;
    assert_eq!(told, [waiting(), accepted(&home, 2, &[])]);
    shell.shutdown().await;
}

/// C8 and J2: Arr's log in the folder chosen during the hold is an old one,
/// so ESI still settles the jump, or its silence does after 30 s.
#[tokio::test]
async fn a_scan_still_waits_when_another_folder_is_chosen() {
    for is_esi_silent in [false, true] {
        let setup = Setup::new().await;
        let time = &setup.time;
        let games = time.eve_logs_in("Games");
        FakeLog::start(&games, ARR, "Arr", time.now()).arrive(time.now(), "J105443");
        let (shell, home) = setup.arr_held().await;
        ctrl_v(&shell, &home, J123555, SCAN).await;

        time.picker.pick(&games);
        assert!(shell.choose_log_folder().await.unwrap());
        time.run_to(&shell, 9).await;
        assert_eq!(notices(&shell), [waiting()]);
        if is_esi_silent {
            time.sso.set_routes_down(&["location", "online", "ship"]);
            time.run_to(&shell, 36).await;
        } else {
            time.sso
                .update_character(ARR, |arr| arr.solar_system_id = JITA);
            time.run_to(&shell, 18).await;
        }

        let told = notices_reach(&shell, 2).await;
        assert_eq!(told, [waiting(), accepted(&home, 2, &[])]);
        shell.shutdown().await;
    }
}

/// S85 (P2).
#[tokio::test]
async fn a_waiting_scan_is_ignored_if_the_held_jump_was_a_respawn() {
    let setup = Setup::new().await;
    let time = &setup.time;
    let (shell, home) = setup.arr_held().await;
    ctrl_v(&shell, &home, J123555, SCAN).await;

    time.sso.update_character(ARR, |arr| {
        arr.solar_system_id = JITA;
        arr.station_id = Some(JITA_STATION);
        arr.ship_type_id = CAPSULE;
    });
    time.run_to(&shell, 24).await;

    let told = notices_reach(&shell, 2).await;
    assert_eq!(told, [waiting(), ignored("Jita isn't showing on the map")]);
    assert_eq!(sig_ids(&shell, J123555).await, Some(vec![]));
    assert_eq!(sig_ids(&shell, JITA).await, None);
    shell.shutdown().await;
}

/// P2 in Thera, the only J-space system to respawn in: Arr gives it a card
/// without a jump (#607).
#[tokio::test]
async fn a_waiting_scan_goes_in_after_a_respawn_in_thera() {
    let setup = Setup::new().await;
    let time = &setup.time;
    let (shell, home) = setup.arr_at_home().await;
    time.log(ARR, "Thera");
    time.run_to(&shell, 6).await;
    ctrl_v(&shell, &home, J123555, SCAN).await;
    assert!(matches!(notices(&shell)[..], [Notice::PasteWaiting { .. }]));

    time.sso.update_character(ARR, |arr| {
        arr.solar_system_id = THERA;
        arr.station_id = Some(THERA_STATION);
        arr.ship_type_id = CAPSULE;
    });
    time.run_to(&shell, 24).await;

    notices_reach(&shell, 2).await;
    let ids = sig_ids(&shell, THERA).await.unwrap();
    assert_eq!(ids, ["ABC-123", "DEF-456"]);
    assert_eq!(sig_ids(&shell, J123555).await, Some(vec![]));
    assert_eq!(view(&shell).await.connections, vec![], "no jump");
    shell.shutdown().await;
}

/// Another character in Thera gives it a card, so it is showing, and Arr's
/// jump needn't be settled for the scan to go in (D6 and D32 of #745).
#[tokio::test]
async fn a_waiting_scan_goes_in_once_another_character_shows_its_system() {
    let setup = Setup::new().await;
    let time = &setup.time;
    let (shell, home) = setup.arr_at_home().await;
    time.log(ARR, "Thera");
    time.run_to(&shell, 6).await;
    ctrl_v(&shell, &home, J123555, SCAN).await;
    assert_eq!(sig_ids(&shell, THERA).await, None);

    time.start_log(BEE);
    time.log(BEE, "Thera");
    time.log_in(&shell, BEE, "Bee", THERA).await;
    time.run_to(&shell, 12).await;

    let told = notices_reach(&shell, 2).await;
    assert!(matches!(
        told[1],
        Notice::PasteAccepted {
            system_id: THERA,
            ..
        }
    ));
    let ids = sig_ids(&shell, THERA).await.unwrap();
    assert_eq!(ids, ["ABC-123", "DEF-456"]);
    assert_eq!(view(&shell).await.connections, vec![], "still held");
    shell.shutdown().await;
}

/// S86 (P2): ESI names the old system until the jump is dropped, 30 s after
/// it was read.
#[tokio::test]
async fn a_waiting_scan_is_ignored_if_esi_contradicts_the_log() {
    let setup = Setup::new().await;
    let time = &setup.time;
    let (shell, home) = setup.arr_held().await;
    ctrl_v(&shell, &home, J123555, SCAN).await;
    time.run_to(&shell, 34).await;
    assert_eq!(notices(&shell), [waiting()]);

    time.run_to(&shell, 36).await;

    let told = notices_reach(&shell, 2).await;
    let reason = "EVE's servers say Arr isn't in Jita.";
    assert_eq!(told, [waiting(), ignored(reason)]);
    assert_eq!(sig_ids(&shell, J123555).await, Some(vec![]));
    shell.shutdown().await;
}

/// S84 (P1, P2), by the clipboard.
#[tokio::test]
async fn a_scan_copied_during_a_held_jump_goes_into_its_new_system_once_mapped() {
    let setup = Setup::new().await;
    let time = &setup.time;
    let (shell, home) = setup.arr_held().await;
    let mut clipboard = FakeClipboard::default();
    shell.watch_clipboard_every(clipboard.clone(), Duration::from_millis(10));
    // What the clipboard holds at the first read is old. Once the invite is
    // on it, it has been read.
    shell.copy_invite(home.clone()).await.unwrap();

    clipboard.write_text(SCAN).unwrap();
    assert_eq!(notices_reach(&shell, 1).await, [waiting()]);

    time.sso
        .update_character(ARR, |arr| arr.solar_system_id = JITA);
    time.run_to(&shell, 12).await;

    let told = notices_reach(&shell, 2).await;
    assert_eq!(told, [waiting(), accepted(&home, 2, &[])]);
    let ids = sig_ids(&shell, JITA).await.unwrap();
    assert_eq!(ids, ["ABC-123", "DEF-456"]);
    shell.shutdown().await;
}

/// S87 (P2, H6).
#[tokio::test]
async fn a_waiting_scan_goes_where_the_held_jump_led_even_if_the_character_jumps_on() {
    let setup = Setup::new().await;
    let time = &setup.time;
    let (shell, home) = setup.arr_held().await;
    ctrl_v(&shell, &home, J123555, SCAN).await;
    time.run_to(&shell, 12).await;

    time.log(ARR, "J105443");
    time.run_to(&shell, 13).await;

    let told = notices_reach(&shell, 2).await;
    assert_eq!(told, [waiting(), accepted(&home, 2, &[])]);
    let ids = sig_ids(&shell, JITA).await.unwrap();
    assert_eq!(ids, ["ABC-123", "DEF-456"]);
    assert_eq!(sig_ids(&shell, J105443).await, Some(vec![]));
    shell.shutdown().await;
}

/// S88 (P2, M2).
#[tokio::test]
async fn a_waiting_scan_goes_in_at_once_when_a_peer_puts_the_system_on_the_map() {
    let setup = Setup::new().await;
    let (shell, home) = setup.arr_at_home().await;
    let dir = tempfile::tempdir().unwrap();
    let peer = open_on_network(dir.path(), &setup.network, offline_login()).await;
    peer.join_map(invite(&shell, &home).await).await.unwrap();
    eventually("the map to reach the peer", || async {
        peer.get_active_map_view().await.unwrap().map
    })
    .await;
    setup.time.log(ARR, "Jita");
    setup.time.run_to(&shell, 6).await;
    ctrl_v(&shell, &home, J123555, SCAN).await;

    // Time stands still: nothing more is heard of Arr.
    peer.pin_system(home.clone(), JITA).await.unwrap();

    let told = notices_reach(&shell, 2).await;
    assert_eq!(told, [waiting(), accepted(&home, 2, &[])]);
    let shown = view(&shell).await;
    assert_eq!(shown.connections, vec![], "still held");
    let ids = sig_ids(&shell, JITA).await.unwrap();
    assert_eq!(ids, ["ABC-123", "DEF-456"]);
    shell.shutdown().await;
    peer.shutdown().await;
}

/// S89 (P3): in the other order, nothing would be missing from the last one.
#[tokio::test]
async fn waiting_scans_go_in_in_the_order_they_were_pasted() {
    let setup = Setup::new().await;
    let time = &setup.time;
    let (shell, home) = setup.arr_held().await;
    ctrl_v(&shell, &home, J123555, SCAN).await;
    time.run_to(&shell, 7).await;
    ctrl_v(&shell, &home, J123555, SMALLER_SCAN).await;

    time.sso
        .update_character(ARR, |arr| arr.solar_system_id = JITA);
    time.run_to(&shell, 12).await;

    let told = notices_reach(&shell, 4).await;
    let first = accepted(&home, 2, &[]);
    let second = accepted(&home, 0, &["DEF-456"]);
    assert_eq!(told, [waiting(), waiting(), first, second]);
    shell.shutdown().await;
}

/// S90 (P4). A scan of Bee's system, pasted now, goes into Arr's new one:
/// X13, which is accepted, as nothing in a scan says whose it is.
#[tokio::test]
async fn a_scan_follows_the_latest_jump_even_a_held_one() {
    let setup = Setup::new().await;
    let time = &setup.time;
    let (shell, home) = setup.arr_at_home().await;
    time.start_log(BEE);
    time.log(BEE, "J123555");
    time.log_in(&shell, BEE, "Bee", J123555).await;
    time.run_to(&shell, 10).await;
    time.log(BEE, "J105443");
    time.run_to(&shell, 11).await;
    assert_eq!(view(&shell).await.selected, Some(J105443));

    time.log(ARR, "Jita");
    time.run_to(&shell, 12).await;
    // The view that selects Arr's system may not have reached the UI yet.
    ctrl_v(&shell, &home, J105443, SCAN).await;
    assert_eq!(notices(&shell), [waiting()]);

    time.sso
        .update_character(ARR, |arr| arr.solar_system_id = JITA);
    time.run_to(&shell, 18).await;
    let told = notices_reach(&shell, 2).await;
    assert_eq!(told, [waiting(), accepted(&home, 2, &[])]);
    assert_eq!(sig_ids(&shell, J105443).await, Some(vec![]));
    shell.shutdown().await;
}

/// P4: a held jump that isn't the latest one.
#[tokio::test]
async fn a_scan_goes_to_a_character_that_jumped_since_the_held_jump() {
    let setup = Setup::new().await;
    let time = &setup.time;
    let (shell, home) = setup.arr_at_home().await;
    time.start_log(BEE);
    time.log(BEE, "J123555");
    time.log_in(&shell, BEE, "Bee", J123555).await;
    time.run_to(&shell, 10).await;
    time.log(ARR, "Jita");
    time.run_to(&shell, 11).await;
    time.log(BEE, "J105443");
    time.run_to(&shell, 12).await;

    ctrl_v(&shell, &home, J105443, SCAN).await;

    let ids = sig_ids(&shell, J105443).await.unwrap();
    assert_eq!(ids, ["ABC-123", "DEF-456"]);
    shell.shutdown().await;
}

/// P4 with J6: Bee has just logged in to EVE, so ESI still calls it offline.
#[tokio::test]
async fn a_scan_follows_the_jump_of_a_character_esi_shows_offline() {
    let setup = Setup::new().await;
    let time = &setup.time;
    let (shell, home) = setup.arr_at_home().await;
    time.start_log(BEE);
    time.log(BEE, "J123555");
    time.log_in(&shell, BEE, "Bee", J123555).await;
    time.sso.update_character(BEE, |bee| bee.online = false);
    time.run_to(&shell, 10).await;

    time.log(BEE, "J105443");
    time.run_to(&shell, 11).await;
    ctrl_v(&shell, &home, J123555, SCAN).await;
    let ids = sig_ids(&shell, J105443).await.unwrap();
    assert_eq!(ids, ["ABC-123", "DEF-456"]);
    assert_eq!(sig_ids(&shell, J123555).await, Some(vec![]));

    time.run_to(&shell, 20).await;
    time.log(BEE, "Jita");
    time.run_to(&shell, 21).await;
    ctrl_v(&shell, &home, J105443, SCAN).await;
    let bee_waits = Notice::PasteWaiting {
        character: "Bee".into(),
        system_name: "Jita".into(),
    };
    assert_eq!(notices(&shell).last(), Some(&bee_waits));
    shell.shutdown().await;
}

/// S92 (P5, M5).
#[tokio::test]
async fn a_system_clicked_during_the_hold_takes_scans_at_once_and_stays_selected() {
    let setup = Setup::new().await;
    let time = &setup.time;
    let (shell, home) = setup.arr_held().await;
    shell
        .select_system(home.clone(), Some(J123555))
        .await
        .unwrap();

    ctrl_v(&shell, &home, J123555, SCAN).await;
    let ids = sig_ids(&shell, J123555).await.unwrap();
    assert_eq!(ids, ["ABC-123", "DEF-456"]);

    time.sso
        .update_character(ARR, |arr| arr.solar_system_id = JITA);
    time.run_to(&shell, 12).await;
    assert_eq!(sig_ids(&shell, JITA).await, Some(vec![]), "mapped");
    assert_eq!(view(&shell).await.selected, Some(J123555));
    assert_eq!(notices(&shell).len(), 1, "{:?}", notices(&shell));
    shell.shutdown().await;
}

/// S93 (P5, M5).
#[tokio::test]
async fn a_system_clicked_before_the_held_jump_takes_no_scans() {
    let setup = Setup::new().await;
    let time = &setup.time;
    let (shell, home) = setup.arr_at_home().await;
    shell.pin_system(home.clone(), J105443).await.unwrap();
    shell
        .select_system(home.clone(), Some(J105443))
        .await
        .unwrap();
    time.log(ARR, "Jita");
    time.run_to(&shell, 6).await;

    ctrl_v(&shell, &home, J105443, SCAN).await;
    assert_eq!(notices(&shell), [waiting()]);

    time.sso
        .update_character(ARR, |arr| arr.solar_system_id = JITA);
    time.run_to(&shell, 12).await;
    let told = notices_reach(&shell, 2).await;
    assert_eq!(told, [waiting(), accepted(&home, 2, &[])]);
    assert_eq!(sig_ids(&shell, J105443).await, Some(vec![]));
    assert_eq!(view(&shell).await.selected, Some(JITA));
    shell.shutdown().await;
}

/// S94 (H7, P3): quitting loses both, X14, which is accepted.
#[tokio::test]
async fn neither_a_held_jump_nor_a_waiting_scan_survives_a_restart() {
    let setup = Setup::new().await;
    let time = &setup.time;
    let (shell, home) = setup.arr_held().await;
    ctrl_v(&shell, &home, J123555, SCAN).await;
    assert_eq!(notices(&shell), [waiting()]);
    shell.shutdown().await;
    drop(shell);

    let shell = setup.open().await;
    time.sso
        .update_character(ARR, |arr| arr.solar_system_id = JITA);
    // Past the end of the hold, had there still been one.
    time.run_to(&shell, 40).await;

    assert_eq!(arr_is_in(&shell), Some(JITA));
    let shown = view(&shell).await;
    let systems: Vec<u32> = shown.systems.iter().map(|s| s.id).collect();
    assert_eq!((systems, shown.connections), (vec![J123555], vec![]));
    assert_eq!(notices(&shell), []);
    shell.shutdown().await;
}

/// Nothing settles its jump any more.
#[tokio::test]
async fn a_scan_that_waits_for_a_character_that_logs_out_is_ignored() {
    let setup = Setup::new().await;
    let (shell, home) = setup.arr_held().await;
    ctrl_v(&shell, &home, J123555, SCAN).await;

    shell.logout_character(CharacterId(ARR)).await.unwrap();

    let told = notices_reach(&shell, 2).await;
    assert_eq!(told, [waiting(), ignored("Jita isn't showing on the map")]);
    shell.shutdown().await;
}

/// J2: a new file moves the character at once and settles nothing. Scans go
/// where it is now, and those from before still wait.
#[tokio::test]
async fn a_new_log_during_the_hold_leaves_the_scans_waiting_that_were_pasted_before() {
    let setup = Setup::new().await;
    let time = &setup.time;
    let (shell, home) = setup.arr_at_home().await;
    shell.pin_system(home.clone(), J105443).await.unwrap();
    time.log(ARR, "Jita");
    time.run_to(&shell, 6).await;
    ctrl_v(&shell, &home, J123555, SCAN).await;

    time.start_log(ARR);
    time.log(ARR, "J105443");
    time.run_to(&shell, 10).await;
    ctrl_v(&shell, &home, J105443, SMALLER_SCAN).await;
    assert_eq!(sig_ids(&shell, J105443).await.unwrap(), ["ABC-123"]);
    assert_eq!(notices(&shell).len(), 2, "{:?}", notices(&shell));

    // ESI still names the first system.
    time.run_to(&shell, 40).await;
    let told = notices_reach(&shell, 3).await;
    let reason = "EVE's servers say Arr isn't in Jita.";
    assert_eq!(told[2], ignored(reason));
    shell.shutdown().await;
}

/// A scan pasted while the new system is on the map goes in at once. If the
/// system has left the map again by the next one, that one waits.
#[tokio::test]
async fn a_scan_waits_when_the_system_has_left_the_map_again() {
    let setup = Setup::new().await;
    let time = &setup.time;
    let (shell, home) = setup.arr_held().await;
    shell.pin_system(home.clone(), JITA).await.unwrap();
    ctrl_v(&shell, &home, JITA, SMALLER_SCAN).await;
    assert_eq!(notices(&shell), [accepted(&home, 1, &[])]);
    shell.unpin_system(home.clone(), JITA).await.unwrap();

    ctrl_v(&shell, &home, J123555, SCAN).await;
    assert_eq!(notices(&shell).last(), Some(&waiting()));

    time.sso
        .update_character(ARR, |arr| arr.solar_system_id = JITA);
    time.run_to(&shell, 12).await;
    eventually("the scan in Jita", || async {
        (sig_ids(&shell, JITA).await? == ["ABC-123", "DEF-456"]).then_some(())
    })
    .await;
    shell.shutdown().await;
}

/// P4: a jump that is mapped at once, before the view that shows it has
/// reached the UI.
#[tokio::test]
async fn a_scan_follows_the_latest_jump_before_the_ui_shows_it() {
    let setup = Setup::new().await;
    let time = &setup.time;
    let (shell, home) = setup.arr_at_home().await;
    time.log(ARR, "J105443");
    time.run_to(&shell, 6).await;

    ctrl_v(&shell, &home, J123555, SCAN).await;

    let ids = sig_ids(&shell, J105443).await.unwrap();
    assert_eq!(ids, ["ABC-123", "DEF-456"]);
    assert_eq!(sig_ids(&shell, J123555).await, Some(vec![]));
    shell.shutdown().await;
}
