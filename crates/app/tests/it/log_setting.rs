//! The setting that has jumps mapped from EVE's logs, and what Settings says
//! about it. S, F, N and V numbers are those of #541.

use std::fs;

use crate::common::Recorder;
use crate::common::timeline::Timeline;
use polarized_app::topic::{EveLogs, Installation, LogStatus, UiMapId};
use polarized_app::{OpenOptions, Shell};
use polarized_eve_logs::Os;

const ARR: u64 = 2112625428;
const J123555: u32 = 31000709;
const J105443: u32 = 31000007;
const J214534: u32 = 31000100;
const JITA: u32 = 30000142;

/// What Settings shows. Every push so far says the same as the topic.
fn eve_logs(shell: &Shell<Recorder>) -> Option<EveLogs> {
    let now = shell.get_installation().eve_logs;
    if let Some(pushed) = shell.sink().last::<Installation>() {
        assert_eq!(pushed.eve_logs, now);
    }
    now
}

fn reads_logs(shell: &Shell<Recorder>) -> bool {
    eve_logs(shell).unwrap().read
}

fn status(shell: &Shell<Recorder>) -> Option<LogStatus> {
    eve_logs(shell).unwrap().status
}

/// That the logs in the folder of `time` are read.
fn reading(time: &Timeline) -> Option<LogStatus> {
    let path = time.eve_logs().display().to_string();
    Some(LogStatus::Reading { path })
}

/// Quits, so that the installation can be opened again.
async fn quit(shell: Shell<Recorder>) {
    shell.shutdown().await;
    drop(shell);
}

/// The active map's connections, as `(low, high)` system pairs.
async fn connections(shell: &Shell<Recorder>) -> Vec<(u32, u32)> {
    let view = shell.get_active_map_view().await.unwrap().map.unwrap();
    view.connections.iter().map(|c| (c.a, c.b)).collect()
}

/// An installation with a map whose home is J123555, where Arr is by ESI
/// and by its log, at 5 s.
async fn arr_at_home(time: &Timeline) -> (Shell<Recorder>, UiMapId) {
    let shell = time.open().await;
    let home = shell.create_map("Home".into()).await.unwrap();
    shell.add_home(home.clone(), J123555).await.unwrap();
    time.start_log(ARR);
    time.log(ARR, "J123555");
    time.log_in(&shell, ARR, "Arr Glarks", J123555).await;
    time.run_to(&shell, 5).await;
    (shell, home)
}

/// S99 (F4, V3, C8).
#[tokio::test]
async fn switched_off_during_a_hold_no_file_is_opened_and_esi_settles_the_jump() {
    let time = Timeline::new().await;
    let (shell, _) = arr_at_home(&time).await;
    time.log(ARR, "Jita");
    time.run_to(&shell, 6).await;
    assert_eq!(connections(&shell).await, vec![], "held");

    shell.set_log_reading(false).await.unwrap();
    assert_eq!(
        eve_logs(&shell),
        Some(EveLogs {
            read: false,
            status: None
        })
    );
    let asked = time.files.asked();
    time.run_to(&shell, 15).await;
    assert_eq!(connections(&shell).await, vec![], "still held");
    time.sso
        .update_character(ARR, |arr| arr.solar_system_id = JITA);
    time.run_to(&shell, 25).await;
    assert_eq!(connections(&shell).await, vec![(JITA, J123555)]);
    assert_eq!(time.files.asked(), asked);
    shell.shutdown().await;
}

/// F4: ESI's jumps don't wait for the log any more, as they do for 10 s
/// while it is the jump source (C3).
#[tokio::test]
async fn switched_off_esis_jumps_are_mapped_as_soon_as_it_sees_them() {
    let time = Timeline::new().await;
    let (shell, _) = arr_at_home(&time).await;
    shell.set_log_reading(false).await.unwrap();
    time.sso
        .update_character(ARR, |arr| arr.solar_system_id = J105443);
    // Its location is asked for every 5 s.
    time.run_to(&shell, 11).await;
    assert_eq!(connections(&shell).await, vec![(J105443, J123555)]);
    shell.shutdown().await;
}

/// S100 (F4, J2).
#[tokio::test]
async fn switched_on_nothing_in_the_log_so_far_is_mapped() {
    let time = Timeline::new().await;
    let shell = time.open().await;
    shell.set_log_reading(false).await.unwrap();
    let home = shell.create_map("Home".into()).await.unwrap();
    shell.add_home(home, J123555).await.unwrap();
    time.log_in(&shell, ARR, "Arr Glarks", J123555).await;
    time.start_log(ARR);
    for (secs, system) in [(10, "J105443"), (20, "J214534"), (30, "J123555")] {
        time.log(ARR, system);
        time.run_to(&shell, secs).await;
    }

    shell.set_log_reading(true).await.unwrap();
    assert_eq!(status(&shell), Some(LogStatus::Looking));
    time.run_to(&shell, 31).await;
    assert_eq!(status(&shell), reading(&time));
    assert_eq!(connections(&shell).await, vec![]);

    time.log(ARR, "J214534");
    time.run_to(&shell, 32).await;
    assert_eq!(connections(&shell).await, vec![(J214534, J123555)]);
    shell.shutdown().await;
}

/// S105 (F8, N1): EVE is installed while Polarized runs.
#[tokio::test]
async fn a_folder_that_appears_is_found_within_a_minute_and_shown() {
    let time = Timeline::new().await;
    fs::remove_dir_all(time.eve_logs()).unwrap();
    let shell = time.open().await;
    assert_eq!(status(&shell), Some(LogStatus::Looking));
    time.run_to(&shell, 5).await;
    assert_eq!(status(&shell), Some(LogStatus::NotFound));

    time.start_log(ARR);
    shell.sink().clear();
    time.run_to(&shell, 65).await;
    assert_eq!(status(&shell), reading(&time));
    let pushes = shell.sink().all::<Installation>().len();
    assert_eq!(pushes, 1, "pushed only when it changes");
    shell.shutdown().await;
}

/// S113 (F2): nobody chose, so a version with another default uses that. The
/// other default is that of another system here.
#[tokio::test]
async fn the_default_applies_until_the_user_chooses_and_the_choice_is_kept() {
    let time = Timeline::new().await;
    let open = async |os| time.open_on(os, OpenOptions::default()).await;
    let shell = open(Os::Windows).await;
    assert!(reads_logs(&shell));
    // Another setting is written, not the default for this one.
    shell.set_update_check(false).await.unwrap();
    quit(shell).await;

    let shell = open(Os::MacOs).await;
    let asked = time.files.asked();
    time.run_to(&shell, 5).await;
    assert_eq!(time.files.asked(), asked, "nothing is read there");
    quit(shell).await;

    let shell = open(Os::Linux).await;
    assert!(reads_logs(&shell));
    shell.set_log_reading(false).await.unwrap();
    quit(shell).await;

    // V3: from the start.
    let shell = open(Os::Linux).await;
    assert!(!reads_logs(&shell));
    let asked = time.files.asked();
    time.run_to(&shell, 10).await;
    assert_eq!(time.files.asked(), asked);
    assert_eq!(status(&shell), None);
    shell.shutdown().await;
}

/// F3: a Mac has no default folder, and until the user can choose one there
/// is nothing to switch on.
#[tokio::test]
async fn on_a_mac_there_is_no_setting_yet() {
    let time = Timeline::new().await;
    let shell = time.open_on(Os::MacOs, OpenOptions::default()).await;
    assert_eq!(eve_logs(&shell), None);
    shell.shutdown().await;
}
