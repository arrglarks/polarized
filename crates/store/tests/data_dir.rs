use std::fs;

use polarized_store::{DataDir, FORMAT_VERSION, InstallationRecord, OpenError, Settings};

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
}
