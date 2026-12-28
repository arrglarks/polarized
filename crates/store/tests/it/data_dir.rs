use std::collections::BTreeSet;
use std::fs;
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use polarized_store::{
    DataDir, FORMAT_VERSION, InstallationRecord, KillsChoice, OpenError, Settings,
};

#[test]
fn a_second_open_of_the_same_data_directory_is_refused_while_the_first_is_open() {
    let tmp = tempfile::tempdir().unwrap();
    let first = DataDir::open(tmp.path()).unwrap();

    assert!(matches!(DataDir::open(tmp.path()), Err(OpenError::Locked)));

    drop(first);
    DataDir::open(tmp.path()).unwrap();
}

#[test]
fn a_new_data_directory_starts_with_an_empty_installation_in_the_current_format() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = DataDir::open(tmp.path().join("data")).unwrap();

    assert_eq!(dir.installation(), InstallationRecord::default());
    assert_eq!(dir.installation().format_version, FORMAT_VERSION);
    assert!(dir.maps().unwrap().is_empty());
}

#[test]
fn routes_go_by_their_default_settings_until_the_user_chooses() {
    let settings = Settings::default().route_settings();
    assert_eq!(settings, polarized_core::RouteSettings::default());
}

#[test]
fn data_with_a_newer_format_version_is_refused() {
    let tmp = tempfile::tempdir().unwrap();
    fs::write(
        tmp.path().join("installation.json"),
        r#"{ "format_version": 999, "something_new": true }"#,
    )
    .unwrap();

    match DataDir::open(tmp.path()) {
        Err(OpenError::NewerFormat { found, supported }) => {
            assert_eq!(found, 999);
            assert_eq!(supported, FORMAT_VERSION);
        }
        other => panic!("expected NewerFormat, got {other:?}"),
    }
}

#[test]
fn data_in_the_current_format_opens_with_its_characters() {
    let tmp = tempfile::tempdir().unwrap();
    fs::write(
        tmp.path().join("installation.json"),
        r#"{ "format_version": 1, "characters": [{ "id": 90000001, "name": "Some Character" }], "settings": {} }"#,
    )
    .unwrap();

    let dir = DataDir::open(tmp.path()).unwrap();
    assert_eq!(dir.installation().characters[0].name, "Some Character");
}

#[test]
fn an_updated_installation_is_read_back_after_reopening() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = DataDir::open(tmp.path()).unwrap();
    let map_id = polarized_core::MapId([7; 16]);

    dir.update_installation(|record| record.settings.active_map = Some(map_id))
        .unwrap();
    assert_eq!(dir.installation().settings.active_map, Some(map_id));

    drop(dir);
    let dir = DataDir::open(tmp.path()).unwrap();
    assert_eq!(dir.installation().settings.active_map, Some(map_id));
}

/// On a slow disk a write takes seconds (#638).
#[test]
fn an_installation_can_be_read_while_a_change_to_it_is_being_written() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = DataDir::open(tmp.path()).unwrap();
    let (begin, begun) = mpsc::channel();
    let (finish, finished) = mpsc::channel::<()>();
    let (tell, told) = mpsc::channel();

    thread::scope(|scope| {
        let dir = &dir;
        scope.spawn(move || {
            let changed = dir.update_installation(|record| {
                record.settings.update_check_off = true;
                begin.send(()).unwrap();
                let _ = finished.recv();
            });
            changed.unwrap();
        });
        begun.recv().unwrap();
        scope.spawn(move || tell.send(dir.installation()).unwrap());
        let read = told.recv_timeout(Duration::from_secs(20));
        drop(finish);
        assert_eq!(read, Ok(InstallationRecord::default()));
    });
    assert!(dir.installation().settings.update_check_off);
}

#[test]
fn settings_written_before_the_active_map_existed_still_open() {
    let tmp = tempfile::tempdir().unwrap();
    fs::write(
        tmp.path().join("installation.json"),
        r#"{ "format_version": 1, "characters": [], "settings": {} }"#,
    )
    .unwrap();

    let dir = DataDir::open(tmp.path()).unwrap();
    assert_eq!(dir.installation().settings.active_map, None);
}

#[test]
fn settings_with_the_removed_eol_threshold_still_open_and_ignore_it() {
    let tmp = tempfile::tempdir().unwrap();
    fs::write(
        tmp.path().join("installation.json"),
        r#"{ "format_version": 1, "characters": [],
             "settings": { "eol_threshold_minutes": 60, "shared_characters_confirmed": true } }"#,
    )
    .unwrap();

    let dir = DataDir::open(tmp.path()).unwrap();
    assert_eq!(
        dir.installation().settings,
        Settings {
            active_map: None,
            shared_characters_confirmed: true,
            update_check_off: false,
            dismissed_version: None,
            kills: None,
            kill_warning_range: None,
            kill_sound_off: false,
            kill_notification_off: false,
            route_preference: None,
            route_eol: None,
            route_mass: None,
            route_smallest_hole: None,
            read_eve_logs: None,
            eve_logs_folder: None,
            log_folder_trouble_told: false,
            mac_log_hint_dismissed: false,
            private_destinations: BTreeSet::new(),
        }
    );
}

#[test]
fn settings_from_before_the_update_check_open_with_it_on() {
    let tmp = tempfile::tempdir().unwrap();
    // As 0.10.0 wrote it.
    fs::write(
        tmp.path().join("installation.json"),
        r#"{ "format_version": 1, "characters": [],
             "settings": { "active_map": null, "shared_characters_confirmed": false } }"#,
    )
    .unwrap();

    let settings = DataDir::open(tmp.path()).unwrap().installation().settings;
    assert!(!settings.update_check_off);
    assert_eq!(settings.dismissed_version, None);
    assert_eq!(settings.kills, None);
    assert_eq!(settings.read_eve_logs, None);
    assert_eq!(settings.eve_logs_folder, None);
    assert!(!settings.log_folder_trouble_told);
    assert!(!settings.mac_log_hint_dismissed);
}

/// F3 and F6 of #541: only the path is stored.
#[test]
fn the_chosen_folder_of_eves_logs_is_kept_until_the_defaults_are_used_again() {
    let tmp = tempfile::tempdir().unwrap();
    let file = || fs::read_to_string(tmp.path().join("installation.json")).unwrap();
    let choose = |folder: Option<&str>| {
        let dir = DataDir::open(tmp.path()).unwrap();
        let folder = folder.map(Into::into);
        dir.update_installation(|record| record.settings.eve_logs_folder = folder)
            .unwrap();
    };
    choose(Some("/mnt/games/EVE/logs"));
    assert!(file().contains(r#""eve_logs_folder": "/mnt/games/EVE/logs""#));
    let settings = DataDir::open(tmp.path()).unwrap().installation().settings;
    let folder = settings.eve_logs_folder.unwrap();
    assert_eq!(folder, "/mnt/games/EVE/logs");

    choose(None);
    assert!(!file().contains("eve_logs"), "{}", file());
}

/// S113 of #541.
#[test]
fn whether_logs_are_read_is_kept_once_chosen_and_not_written_before_that() {
    let tmp = tempfile::tempdir().unwrap();
    let file = || fs::read_to_string(tmp.path().join("installation.json")).unwrap();
    let dir = DataDir::open(tmp.path()).unwrap();
    dir.update_installation(|record| record.settings.update_check_off = true)
        .unwrap();
    assert!(!file().contains("eve_logs"), "{}", file());

    for on in [true, false] {
        dir.update_installation(|record| record.settings.read_eve_logs = Some(on))
            .unwrap();
        assert!(file().contains(&format!(r#""read_eve_logs": {on}"#)));
    }
    drop(dir);
    let settings = DataDir::open(tmp.path()).unwrap().installation().settings;
    assert_eq!(settings.read_eve_logs, Some(false));
}

#[test]
fn what_is_chosen_for_kills_is_kept_and_nothing_is_written_before_that() {
    let tmp = tempfile::tempdir().unwrap();
    let file = || fs::read_to_string(tmp.path().join("installation.json")).unwrap();
    let dir = DataDir::open(tmp.path()).unwrap();
    // Another setting is written, not the default for this one.
    dir.update_installation(|record| record.settings.update_check_off = true)
        .unwrap();
    assert_eq!(dir.installation().settings.kills, None);
    assert!(!file().contains("kills"), "{}", file());

    for (choice, written) in [
        (KillsChoice::Off, "off"),
        (KillsChoice::ShowAndWarn, "show_and_warn"),
        (KillsChoice::Show, "show"),
    ] {
        dir.update_installation(|record| record.settings.kills = Some(choice))
            .unwrap();
        assert!(file().contains(&format!(r#""kills": "{written}""#)));
    }
    drop(dir);
    let settings = DataDir::open(tmp.path()).unwrap().installation().settings;
    assert_eq!(settings.kills, Some(KillsChoice::Show));
}

#[test]
fn a_choice_for_kills_from_a_later_version_opens_as_none_made() {
    for later in [r#""show_and_hide""#, r#"{ "show": true }"#, "null"] {
        let tmp = tempfile::tempdir().unwrap();
        fs::write(
            tmp.path().join("installation.json"),
            format!(
                r#"{{ "format_version": 1, "characters": [],
                     "settings": {{ "update_check_off": true, "kills": {later},
                                    "kill_sound": "horn" }} }}"#
            ),
        )
        .unwrap();

        let settings = DataDir::open(tmp.path()).unwrap().installation().settings;
        assert_eq!(settings.kills, None, "{later}");
        assert!(settings.update_check_off, "the rest is read");
    }
}

#[test]
fn the_warning_range_is_3_until_another_is_chosen_which_is_kept() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = DataDir::open(tmp.path()).unwrap();
    assert_eq!(dir.installation().settings.warning_range(), 3);
    let file = fs::read_to_string(tmp.path().join("installation.json")).unwrap();
    assert!(!file.contains("kill_warning_range"), "{file}");

    dir.update_installation(|record| record.settings.kill_warning_range = Some(0))
        .unwrap();
    drop(dir);

    let settings = DataDir::open(tmp.path()).unwrap().installation().settings;
    assert_eq!(settings.warning_range(), 0);
}

#[test]
fn a_warning_range_that_makes_no_sense_here_still_opens() {
    for (written, range) in [("25", 10), ("-1", 3), (r#""far""#, 3), ("null", 3)] {
        let tmp = tempfile::tempdir().unwrap();
        fs::write(
            tmp.path().join("installation.json"),
            format!(
                r#"{{ "format_version": 1, "characters": [],
                     "settings": {{ "kill_warning_range": {written} }} }}"#
            ),
        )
        .unwrap();

        let settings = DataDir::open(tmp.path()).unwrap().installation().settings;
        assert_eq!(settings.warning_range(), range, "{written}");
    }
}
