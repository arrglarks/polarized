//! The setting that has jumps mapped from EVE's logs, and what Settings says
//! about it. S, F, N and V numbers are those of #541.

use std::fs;
use std::path::{Path, PathBuf};

use crate::common::timeline::Timeline;
use crate::common::{Recorder, eventually};
use polarized_app::topic::{EveLogs, Installation, LogNotice, LogStatus, UiMapId};
use polarized_app::{ErrorKind, OpenOptions, Shell};
use polarized_eve_logs::Os;
use polarized_eve_logs::fake::FakeLog;

const ARR: u64 = 2112625428;
const J123555: u32 = 31000709;
const J105443: u32 = 31000007;
const J214534: u32 = 31000100;
const JITA: u32 = 30000142;

/// What Settings shows. Every push so far says the same as the topic.
fn eve_logs(shell: &Shell<Recorder>) -> EveLogs {
    let now = shell.get_installation().eve_logs;
    if let Some(pushed) = shell.sink().last::<Installation>() {
        assert_eq!(pushed.eve_logs, now);
    }
    now
}

fn reads_logs(shell: &Shell<Recorder>) -> bool {
    eve_logs(shell).read
}

fn status(shell: &Shell<Recorder>) -> Option<LogStatus> {
    eve_logs(shell).status
}

/// That the logs in the default folder are read.
fn reading(time: &Timeline) -> Option<LogStatus> {
    reading_in(&time.eve_logs())
}

/// That those in `logs` are.
fn reading_in(logs: &Path) -> Option<LogStatus> {
    let path = logs.display().to_string();
    Some(LogStatus::Reading { path })
}

/// That those in `logs` can't be.
fn cannot_read(logs: &Path) -> Option<LogStatus> {
    let path = logs.display().to_string();
    Some(LogStatus::CantRead { path })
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
        EveLogs {
            read: false,
            status: None,
            can_use_defaults: false,
            on_a_mac: false,
            notice: None,
        }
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

/// Opens as on a Mac, whose Documents folder has EVE's logs.
async fn open_on_a_mac(time: &Timeline) -> Shell<Recorder> {
    time.open_on(Os::MacOs, OpenOptions::default()).await
}

/// S101 (F3, V3).
#[tokio::test]
async fn on_a_mac_nothing_is_read_or_asked_before_the_user_chooses_a_folder() {
    let time = Timeline::new().await;
    let shell = open_on_a_mac(&time).await;
    time.log_in(&shell, ARR, "Arr Glarks", J123555).await;
    time.run_to(&shell, 70).await;
    assert_eq!(
        eve_logs(&shell),
        EveLogs {
            read: false,
            status: None,
            can_use_defaults: false,
            on_a_mac: true,
            notice: Some(LogNotice::MacHint),
        }
    );
    assert_eq!(time.files.asked(), 0);
    assert_eq!(time.picker.opened(), Vec::<Option<PathBuf>>::new());
    shell.shutdown().await;
}

/// S102 (F3).
#[tokio::test]
async fn on_a_mac_ticking_asks_for_the_folder_once() {
    let time = Timeline::new().await;
    let shell = open_on_a_mac(&time).await;

    time.picker.cancel();
    assert!(!shell.set_log_reading(true).await.unwrap());
    assert!(!reads_logs(&shell));
    time.run_to(&shell, 5).await;
    assert_eq!(time.files.asked(), 0, "V3: also after a cancelled one");

    time.picker.pick(time.eve_logs());
    assert!(shell.set_log_reading(true).await.unwrap());
    assert!(reads_logs(&shell));
    time.run_to(&shell, 6).await;
    assert_eq!(status(&shell), reading(&time));
    let documents_logs = Some(time.eve_logs());
    let opened = [documents_logs.clone(), documents_logs];
    assert_eq!(time.picker.opened(), opened);

    assert!(!shell.set_log_reading(false).await.unwrap());
    assert!(!reads_logs(&shell));
    assert!(shell.set_log_reading(true).await.unwrap());
    time.run_to(&shell, 7).await;
    assert_eq!(status(&shell), reading(&time));
    assert_eq!(time.picker.opened(), opened, "without a picker");
    shell.shutdown().await;
}

/// S103 (F7): what each folder stands for is tested with the log reader.
#[tokio::test]
async fn a_folder_without_chat_logs_is_refused_and_the_earlier_choice_stays() {
    let time = Timeline::new().await;
    let shell = time.open().await;
    let logs = time.eve_logs_in("Games");
    time.picker.pick(logs.parent().unwrap());
    assert!(shell.choose_log_folder().await.unwrap());
    time.run_to(&shell, 1).await;
    assert_eq!(status(&shell), reading_in(&logs));

    let wrong = logs.join("Gamelogs");
    fs::create_dir(&wrong).unwrap();
    time.picker.pick(&wrong);
    let refused = shell.choose_log_folder().await.unwrap_err();
    assert_eq!(refused.kind, ErrorKind::InvalidArgument);
    let message = format!(
        "{} has no chat logs. Choose EVE's logs folder, such as Documents/EVE/logs.",
        wrong.display()
    );
    assert_eq!(refused.message, message);

    time.files.lock(&time.eve_logs().join("Chatlogs"));
    time.picker.pick(time.eve_logs());
    let refused = shell.choose_log_folder().await.unwrap_err();
    assert_eq!(refused.kind, ErrorKind::Storage);
    let message = format!("Can't read {}.", time.eve_logs().display());
    assert_eq!(refused.message, message);

    time.run_to(&shell, 5).await;
    assert_eq!(status(&shell), reading_in(&logs));
    shell.shutdown().await;
}

/// S104 (F6).
#[tokio::test]
async fn only_the_chosen_folder_is_read_until_the_defaults_are_used_again() {
    let time = Timeline::new().await;
    let (shell, _) = arr_at_home(&time).await;
    let in_default = time.log_path(ARR);
    assert!(!eve_logs(&shell).can_use_defaults);

    let games = time.eve_logs_in("Games");
    time.picker.pick(&games);
    assert!(shell.choose_log_folder().await.unwrap());
    assert_eq!(
        time.picker.opened(),
        [Some(time.eve_logs())],
        "where they were read"
    );
    assert!(eve_logs(&shell).can_use_defaults);
    time.run_to(&shell, 6).await;
    let reads = time.files.reads(&in_default).len();
    time.log(ARR, "J105443");
    time.run_to(&shell, 11).await;
    assert_eq!(status(&shell), reading_in(&games));
    assert_eq!(connections(&shell).await, vec![], "nobody reads that log");
    assert_eq!(time.files.reads(&in_default).len(), reads);

    // J2: what is there already is no jump, and what comes then is.
    time.start_log_in(&games, ARR);
    time.log(ARR, "J123555");
    time.run_to(&shell, 20).await;
    time.log(ARR, "J214534");
    time.run_to(&shell, 21).await;
    assert_eq!(connections(&shell).await, vec![(J214534, J123555)]);

    shell.use_default_log_folders().await.unwrap();
    assert!(!eve_logs(&shell).can_use_defaults);
    time.run_to(&shell, 22).await;
    assert_eq!(status(&shell), reading(&time));
    assert_eq!(connections(&shell).await, vec![(J214534, J123555)]);
    shell.shutdown().await;
}

/// F6: also when another one was chosen before, or none is read.
#[tokio::test]
async fn a_cancelled_picker_changes_nothing() {
    let time = Timeline::new().await;
    let shell = time.open().await;
    time.run_to(&shell, 1).await;
    let games = time.eve_logs_in("Games");
    for chosen in [None, Some(&games)] {
        if let Some(folder) = chosen {
            time.picker.pick(folder);
            assert!(shell.choose_log_folder().await.unwrap());
            time.run_to(&shell, 2).await;
        }
        for on in [true, false] {
            shell.set_log_reading(on).await.unwrap();
            time.run_to(&shell, 3).await;
            let before = eve_logs(&shell);
            shell.sink().clear();
            time.picker.cancel();
            assert!(!shell.choose_log_folder().await.unwrap());
            time.run_to(&shell, 4).await;
            assert_eq!(eve_logs(&shell), before);
            assert_eq!(shell.sink().all::<Installation>(), []);
        }
    }
    shell.shutdown().await;
}

/// F6, V3: who has switched reading off, or on a Mac not on yet, only says
/// where to read once it is on.
#[tokio::test]
async fn choosing_a_folder_does_not_switch_reading_on() {
    for os in [Os::Linux, Os::MacOs] {
        let time = Timeline::new().await;
        let shell = time.open_on(os, OpenOptions::default()).await;
        if os == Os::Linux {
            shell.set_log_reading(false).await.unwrap();
        }
        time.picker.pick(time.eve_logs());
        assert!(shell.choose_log_folder().await.unwrap());
        assert!(!reads_logs(&shell), "{os:?}");
        let asked = time.files.asked();
        time.run_to(&shell, time.secs() + 5).await;
        assert_eq!(time.files.asked(), asked, "{os:?}");

        assert!(shell.set_log_reading(true).await.unwrap());
        time.run_to(&shell, time.secs() + 1).await;
        assert_eq!(status(&shell), reading(&time));
        assert_eq!(time.picker.opened().len(), 1, "without asking again");
        shell.shutdown().await;
    }
}

/// S113 (F2): choosing a folder isn't choosing whether logs are read, where
/// they are by default.
#[tokio::test]
async fn choosing_a_folder_leaves_the_default_for_reading_alone() {
    let time = Timeline::new().await;
    let shell = time.open().await;
    time.picker.pick(time.eve_logs());
    assert!(shell.choose_log_folder().await.unwrap());
    shell.use_default_log_folders().await.unwrap();
    assert!(reads_logs(&shell));
    quit(shell).await;

    // The other default is that of another system here.
    let shell = open_on_a_mac(&time).await;
    assert!(!reads_logs(&shell));
    shell.shutdown().await;
}

/// N1 and N4: Polarized doesn't fall back to the default folders.
#[tokio::test]
async fn a_chosen_folder_that_is_gone_is_told_and_read_again_once_it_is_back() {
    let time = Timeline::new().await;
    let shell = time.open().await;
    let games = time.eve_logs_in("Games");
    time.picker.pick(&games);
    assert!(shell.choose_log_folder().await.unwrap());
    time.run_to(&shell, 1).await;
    assert_eq!(status(&shell), reading_in(&games));

    fs::remove_dir_all(&games).unwrap();
    time.run_to(&shell, 5).await;
    assert_eq!(status(&shell), cannot_read(&games));
    quit(shell).await;

    let shell = time.open().await;
    time.run_to(&shell, 70).await;
    assert_eq!(status(&shell), cannot_read(&games), "after a restart too");

    time.eve_logs_in("Games");
    time.run_to(&shell, 73).await;
    assert_eq!(status(&shell), reading_in(&games));
    shell.shutdown().await;
}

/// The dialog is the system's, so the window behind it can be used where it
/// isn't kept from that.
#[tokio::test]
async fn while_the_picker_is_open_no_other_is_opened_and_the_app_goes_on() {
    let time = Timeline::new().await;
    let (shell, _) = arr_at_home(&time).await;
    let games = time.eve_logs_in("Games");
    let choosing = async { shell.choose_log_folder().await.unwrap() };
    let meanwhile = async {
        eventually("the picker opens", || async {
            (time.picker.opened().len() == 1).then_some(())
        })
        .await;
        assert!(!shell.choose_log_folder().await.unwrap());
        time.log(ARR, "J105443");
        time.run_to(&shell, 11).await;
        assert_eq!(connections(&shell).await, vec![(J105443, J123555)]);
        assert_eq!(time.picker.opened().len(), 1);
        time.picker.pick(&games);
    };
    assert!(tokio::join!(choosing, meanwhile).0);
    time.run_to(&shell, 12).await;
    assert_eq!(status(&shell), reading_in(&games));
    shell.shutdown().await;
}

/// C8 and J2: what the log in the new folder ends with, here another system,
/// settles nothing.
#[tokio::test]
async fn a_jump_held_when_the_folder_changes_is_settled_by_esi() {
    let time = Timeline::new().await;
    let games = time.eve_logs_in("Games");
    FakeLog::start(&games, ARR, "Somebody", time.now()).arrive(time.now(), "J214534");
    let (shell, _) = arr_at_home(&time).await;
    time.log(ARR, "Jita");
    time.run_to(&shell, 6).await;

    time.picker.pick(&games);
    assert!(shell.choose_log_folder().await.unwrap());
    time.run_to(&shell, 9).await;
    assert_eq!(status(&shell), reading_in(&games));
    assert_eq!(connections(&shell).await, vec![], "still held");
    time.sso
        .update_character(ARR, |arr| arr.solar_system_id = JITA);
    time.run_to(&shell, 25).await;
    assert_eq!(connections(&shell).await, vec![(JITA, J123555)]);
    time.run_to(&shell, 70).await;
    assert_eq!(connections(&shell).await, vec![(JITA, J123555)]);
    shell.shutdown().await;
}

/// C8 and H4: 30 s after it was read, not after the folder changed.
#[tokio::test]
async fn a_jump_held_when_the_folder_changes_is_mapped_after_30_s_of_silence() {
    let time = Timeline::new().await;
    let (shell, _) = arr_at_home(&time).await;
    time.log(ARR, "Jita");
    time.sso.set_routes_down(&["location", "online", "ship"]);
    time.run_to(&shell, 20).await;
    let games = time.eve_logs_in("Games");
    time.picker.pick(&games);
    assert!(shell.choose_log_folder().await.unwrap());
    time.run_to(&shell, 34).await;
    assert_eq!(connections(&shell).await, vec![]);
    time.run_to(&shell, 36).await;
    assert_eq!(connections(&shell).await, vec![(JITA, J123555)]);
    shell.shutdown().await;
}
