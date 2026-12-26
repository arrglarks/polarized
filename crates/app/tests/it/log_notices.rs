//! The two notices about EVE's logs: a chosen folder that can't be read, and
//! on a Mac that there is something to choose. S and N numbers are those of
//! #541.

use std::fs;
use std::path::{Path, PathBuf};

use crate::common::Recorder;
use crate::common::timeline::Timeline;
use polarized_app::topic::{Installation, LogNotice, LogStatus};
use polarized_app::{OpenOptions, Shell};
use polarized_eve_logs::Os;

const ARR: u64 = 2112625428;
const J123555: u32 = 31000709;

/// The notice that shows, if one does.
fn notice(shell: &Shell<Recorder>) -> Option<LogNotice> {
    shell.get_installation().eve_logs.notice
}

/// Every notice that came up since the pushes were last cleared.
fn told(shell: &Shell<Recorder>) -> Vec<LogNotice> {
    let pushed = shell.sink().all::<Installation>();
    let mut shown: Vec<_> = pushed.into_iter().map(|i| i.eve_logs.notice).collect();
    shown.dedup();
    shown.into_iter().flatten().collect()
}

/// That the folder `logs` can't be read.
fn cannot_read(logs: &Path) -> LogNotice {
    let path = logs.display().to_string();
    LogNotice::CantRead { path }
}

/// Lets `secs` more seconds pass.
async fn run_for(time: &Timeline, shell: &Shell<Recorder>, secs: u64) {
    time.run_to(shell, time.secs() + secs).await;
}

/// Quits, so that the installation can be opened again.
async fn quit(shell: Shell<Recorder>) {
    shell.shutdown().await;
    drop(shell);
}

/// Lets time pass until Settings says that the chosen folder can be read, or
/// that it can't. That follows its last listing, which is up to 3 s old.
async fn run_until(time: &Timeline, shell: &Shell<Recorder>, is_read: bool) {
    for _ in 0..10 {
        match shell.get_installation().eve_logs.status {
            Some(LogStatus::Reading { .. }) if is_read => return,
            Some(LogStatus::CantRead { .. }) if !is_read => return,
            _ => run_for(time, shell, 1).await,
        }
    }
    panic!("Settings never says that reading is {is_read}");
}

/// S106 (N4).
#[tokio::test]
async fn a_chosen_folder_that_is_gone_is_told_once_until_it_has_worked_again() {
    let time = Timeline::new().await;
    time.start_log(ARR);
    let shell = time.open().await;
    time.log_in(&shell, ARR, "Arr Glarks", J123555).await;
    let games = time.eve_logs_in("Games");
    time.picker.pick(&games);
    assert!(shell.choose_log_folder().await.unwrap());
    run_for(&time, &shell, 20).await;
    assert_eq!(told(&shell), []);

    fs::remove_dir_all(&games).unwrap();
    run_for(&time, &shell, 60).await;
    assert_eq!(notice(&shell), Some(cannot_read(&games)));
    assert_eq!(told(&shell), [cannot_read(&games)]);
    quit(shell).await;

    let shell = time.open().await;
    run_for(&time, &shell, 60).await;
    assert_eq!(notice(&shell), None);
    assert_eq!(told(&shell), [], "none after the restart");

    time.eve_logs_in("Games");
    run_for(&time, &shell, 20).await;
    fs::remove_dir_all(&games).unwrap();
    run_for(&time, &shell, 20).await;
    assert_eq!(told(&shell), [cannot_read(&games)], "a second one");
    let in_default = time.files.reads(&time.log_path(ARR));
    assert!(in_default.is_empty(), "the defaults are never read");
    shell.shutdown().await;
}

/// N4: a folder on a network share can be out of reach for a moment, or
/// come back for one. Neither counts before it has lasted 10 s.
#[tokio::test]
async fn neither_a_moments_trouble_nor_a_moments_working_counts() {
    let time = Timeline::new().await;
    let shell = time.open().await;
    let games = time.eve_logs_in("Games");
    let chatlogs = games.join("Chatlogs");
    time.picker.pick(&games);
    assert!(shell.choose_log_folder().await.unwrap());

    for _ in 0..3 {
        time.files.lock(&chatlogs);
        run_until(&time, &shell, false).await;
        run_for(&time, &shell, 6).await;
        time.files.unlock(&chatlogs);
        run_until(&time, &shell, true).await;
    }
    assert_eq!(told(&shell), []);

    time.files.lock(&chatlogs);
    run_until(&time, &shell, false).await;
    run_for(&time, &shell, 9).await;
    assert_eq!(notice(&shell), None);
    run_for(&time, &shell, 1).await;
    assert_eq!(notice(&shell), Some(cannot_read(&games)));

    for _ in 0..3 {
        time.files.unlock(&chatlogs);
        run_until(&time, &shell, true).await;
        run_for(&time, &shell, 6).await;
        time.files.lock(&chatlogs);
        run_until(&time, &shell, false).await;
        run_for(&time, &shell, 15).await;
    }
    assert_eq!(told(&shell), [cannot_read(&games)], "still the first one");

    // It says that jumps come from EVE's servers, so it goes by itself.
    time.files.unlock(&chatlogs);
    run_until(&time, &shell, true).await;
    run_for(&time, &shell, 9).await;
    assert_eq!(notice(&shell), Some(cannot_read(&games)));
    run_for(&time, &shell, 1).await;
    assert_eq!(notice(&shell), None);
    shell.shutdown().await;
}

/// Reads the logs in a folder that the user has chosen, which is then gone,
/// until the notice about it shows. Returns that folder.
async fn told_of_a_gone_folder(time: &Timeline, shell: &Shell<Recorder>) -> PathBuf {
    let games = time.eve_logs_in("Games");
    time.picker.pick(&games);
    assert!(shell.choose_log_folder().await.unwrap());
    run_for(time, shell, 1).await;
    fs::remove_dir_all(&games).unwrap();
    run_for(time, shell, 20).await;
    assert_eq!(notice(shell), Some(cannot_read(&games)));
    games
}

/// N4.
#[tokio::test]
async fn once_dismissed_it_stays_away_while_the_folder_is_gone() {
    let time = Timeline::new().await;
    let shell = time.open().await;
    told_of_a_gone_folder(&time, &shell).await;
    shell.sink().clear();

    shell.dismiss_log_notice().await.unwrap();
    assert_eq!(shell.sink().all::<Installation>().len(), 1);
    assert_eq!(notice(&shell), None);
    run_for(&time, &shell, 60).await;
    assert_eq!(told(&shell), []);
    quit(shell).await;

    let shell = time.open().await;
    run_for(&time, &shell, 60).await;
    assert_eq!(told(&shell), []);
    shell.shutdown().await;
}

/// N4: its button. A cancelled picker changes nothing (F6).
#[tokio::test]
async fn choosing_a_folder_takes_it_away_and_makes_another_one_due() {
    let time = Timeline::new().await;
    let shell = time.open().await;
    let games = told_of_a_gone_folder(&time, &shell).await;
    time.picker.cancel();
    assert!(!shell.choose_log_folder().await.unwrap());
    assert_eq!(notice(&shell), Some(cannot_read(&games)));

    // The same folder, now that it is back, and then another one.
    for place in ["Games", "Other games"] {
        let folder = time.eve_logs_in(place);
        time.picker.pick(&folder);
        assert!(shell.choose_log_folder().await.unwrap());
        assert_eq!(notice(&shell), None);
        run_for(&time, &shell, 5).await;
        fs::remove_dir_all(&folder).unwrap();
        run_for(&time, &shell, 20).await;
        assert_eq!(notice(&shell), Some(cannot_read(&folder)));
    }
    shell.shutdown().await;
}

/// N4: who switches reading off doesn't use the logs, and the default
/// folders may be gone.
#[tokio::test]
async fn it_shows_only_while_the_chosen_folder_is_to_be_read() {
    let time = Timeline::new().await;
    let shell = time.open().await;
    told_of_a_gone_folder(&time, &shell).await;
    shell.set_log_reading(false).await.unwrap();
    assert_eq!(notice(&shell), None);
    run_for(&time, &shell, 20).await;
    shell.set_log_reading(true).await.unwrap();
    run_for(&time, &shell, 20).await;
    assert_eq!(notice(&shell), None, "told already");

    let games = time.eve_logs_in("Games");
    time.picker.pick(&games);
    assert!(shell.choose_log_folder().await.unwrap());
    fs::remove_dir_all(&games).unwrap();
    shell.set_log_reading(false).await.unwrap();
    shell.sink().clear();
    run_for(&time, &shell, 20).await;
    assert_eq!(told(&shell), [], "switched off");
    shell.set_log_reading(true).await.unwrap();
    shell.use_default_log_folders().await.unwrap();
    fs::remove_dir_all(time.eve_logs()).unwrap();
    run_for(&time, &shell, 70).await;
    assert_eq!(told(&shell), [], "the default ones");
    shell.shutdown().await;
}

/// Opens as on `os`.
async fn open_on(time: &Timeline, os: Os) -> Shell<Recorder> {
    time.open_on(os, OpenOptions::default()).await
}

/// S107 (N4).
#[tokio::test]
async fn on_a_mac_a_character_online_brings_the_hint_until_it_is_dismissed() {
    let time = Timeline::new().await;
    let shell = open_on(&time, Os::MacOs).await;
    run_for(&time, &shell, 5).await;
    assert_eq!(notice(&shell), None, "no character");
    time.log_in(&shell, ARR, "Arr Glarks", J123555).await;
    time.sso.update_character(ARR, |arr| arr.online = false);
    run_for(&time, &shell, 5).await;
    assert_eq!(notice(&shell), None, "none is online");

    time.sso.update_character(ARR, |arr| arr.online = true);
    run_for(&time, &shell, 70).await;
    assert_eq!(notice(&shell), Some(LogNotice::MacHint));
    time.sso.update_character(ARR, |arr| arr.online = false);
    run_for(&time, &shell, 70).await;
    time.sso.update_character(ARR, |arr| arr.online = true);
    run_for(&time, &shell, 70).await;
    assert_eq!(told(&shell), [LogNotice::MacHint], "it stays");
    quit(shell).await;

    let shell = open_on(&time, Os::MacOs).await;
    run_for(&time, &shell, 5).await;
    assert_eq!(notice(&shell), Some(LogNotice::MacHint), "not dismissed");
    shell.dismiss_log_notice().await.unwrap();
    assert_eq!(notice(&shell), None);
    run_for(&time, &shell, 5).await;
    assert_eq!(told(&shell), [LogNotice::MacHint]);
    quit(shell).await;

    let shell = open_on(&time, Os::MacOs).await;
    run_for(&time, &shell, 70).await;
    assert_eq!(told(&shell), []);
    assert_eq!(time.files.asked(), 0, "no file or folder is opened (V3)");
    shell.shutdown().await;
}

/// S107: with the default folders there or not.
#[tokio::test]
async fn windows_and_linux_never_show_the_hint() {
    let time = Timeline::new().await;
    for os in [Os::Windows, Os::Linux] {
        time.eve_logs_in("Documents");
        let shell = open_on(&time, os).await;
        time.log_in(&shell, ARR, "Arr Glarks", J123555).await;
        run_for(&time, &shell, 5).await;
        fs::remove_dir_all(time.eve_logs()).unwrap();
        run_for(&time, &shell, 70).await;
        shell.set_log_reading(false).await.unwrap();
        run_for(&time, &shell, 5).await;
        assert_eq!(told(&shell), [], "{os:?}");
        quit(shell).await;
    }
}

/// N4 (F3): its button does what ticking the setting does.
#[tokio::test]
async fn choosing_a_folder_from_the_hint_switches_the_setting_on() {
    let time = Timeline::new().await;
    let shell = open_on(&time, Os::MacOs).await;
    time.log_in(&shell, ARR, "Arr Glarks", J123555).await;
    run_for(&time, &shell, 5).await;

    let before = shell.get_installation().eve_logs;
    assert_eq!(before.notice, Some(LogNotice::MacHint));
    time.picker.cancel();
    assert!(!shell.set_log_reading(true).await.unwrap());
    run_for(&time, &shell, 5).await;
    assert_eq!(shell.get_installation().eve_logs, before);

    time.picker.pick(time.eve_logs());
    assert!(shell.set_log_reading(true).await.unwrap());
    let chosen = shell.get_installation().eve_logs;
    assert!(chosen.read);
    assert!(!chosen.can_use_defaults, "a Mac has none");
    assert_eq!(chosen.notice, None);

    // Not when it is switched off either: a folder is chosen.
    shell.set_log_reading(false).await.unwrap();
    quit(shell).await;
    let shell = open_on(&time, Os::MacOs).await;
    run_for(&time, &shell, 5).await;
    assert_eq!(told(&shell), []);
    shell.shutdown().await;
}
