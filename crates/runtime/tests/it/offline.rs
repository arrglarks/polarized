//! An installation with no transport: maps created, edited and found again
//! on disk.

use std::fs;
use std::path::Path;
use std::time::Duration;

use polarized_core::{EditError, MapName, System, SystemId, Timestamp};
use polarized_runtime::{
    Character, Installation, Member, MemberError, Offline, OpenError, Settings, SettingsError,
    Status,
};

fn name(s: &str) -> MapName {
    MapName::new(s.to_owned()).unwrap()
}

async fn add_two_connected_systems(member: &Member, a: u32, b: u32) {
    member
        .put_system(System::new(SystemId(a), Timestamp(1)))
        .await
        .unwrap();
    member
        .put_system(System::new(SystemId(b), Timestamp(2)))
        .await
        .unwrap();
    member
        .add_connection(SystemId(a), SystemId(b), Timestamp(3))
        .await
        .unwrap();
}

/// Copies a data directory as it is on disk right now, the way a crash would
/// leave it. `LOCK` is skipped (Windows won't read a locked file); the copy
/// gets a fresh one when opened.
fn copy_dir(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        if entry.file_name() == "LOCK" {
            continue;
        }
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_dir(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), target).unwrap();
        }
    }
}

/// How many change files are waiting to be compacted, across all maps.
fn change_files(dir: &Path) -> usize {
    let mut count = 0;
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            count += change_files(&path);
        } else if path.parent().unwrap().file_name().unwrap() == "changes" {
            count += 1;
        }
    }
    count
}

/// Asserts that a copy of `data` taken now, as after a crash, opens with
/// `member`'s current state.
async fn assert_state_survives_a_crash_now(data: &Path, crashed: &Path, member: &Member) {
    copy_dir(data, crashed);
    let recovered = Installation::open(crashed, Offline).await.unwrap();
    assert_eq!(
        recovered
            .member(member.map_id())
            .unwrap()
            .state()
            .await
            .unwrap(),
        member.state().await.unwrap(),
    );
    recovered.shutdown().await.unwrap();
}

#[tokio::test]
async fn two_maps_are_found_intact_after_shutdown_and_reopen() {
    let tmp = tempfile::tempdir().unwrap();

    let installation = Installation::open(tmp.path(), Offline).await.unwrap();
    let home = installation.create_map(name("Home chain")).await.unwrap();
    let scratch = installation.create_map(name("Scratch")).await.unwrap();
    add_two_connected_systems(&home, 31000001, 31000002).await;
    add_two_connected_systems(&scratch, 30000142, 31000003).await;
    scratch.rename(name("Renamed scratch")).await.unwrap();
    let before = [home.state().await.unwrap(), scratch.state().await.unwrap()];
    installation.shutdown().await.unwrap();

    let reopened = Installation::open(tmp.path(), Offline).await.unwrap();
    let members = reopened.members();
    assert_eq!(members.len(), 2);
    for expected in before {
        let member = reopened
            .member(expected.meta.id)
            .expect("map is found again");
        assert_eq!(member.state().await.unwrap(), expected);
    }
    assert_eq!(
        reopened
            .member(scratch.map_id())
            .unwrap()
            .state()
            .await
            .unwrap()
            .meta
            .name,
        name("Renamed scratch")
    );
    reopened.shutdown().await.unwrap();
}

#[tokio::test]
async fn every_edit_is_on_disk_before_it_returns() {
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("data");
    let installation = Installation::open(&data, Offline).await.unwrap();
    let member = installation.create_map(name("Map")).await.unwrap();

    member
        .put_system(System::new(SystemId(31000001), Timestamp(1)))
        .await
        .unwrap();
    assert_state_survives_a_crash_now(&data, &tmp.path().join("c1"), &member).await;

    member.set_pinned(SystemId(31000001), true).await.unwrap();
    assert_state_survives_a_crash_now(&data, &tmp.path().join("c2"), &member).await;

    member.rename(name("Renamed")).await.unwrap();
    assert_state_survives_a_crash_now(&data, &tmp.path().join("c3"), &member).await;

    installation.shutdown().await.unwrap();
}

#[tokio::test]
async fn leftover_change_files_from_a_crash_are_applied_on_reopen() {
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("data");
    let crashed = tmp.path().join("crashed");
    let installation = Installation::open(&data, Offline).await.unwrap();
    let member = installation.create_map(name("Map")).await.unwrap();
    add_two_connected_systems(&member, 31000001, 31000002).await;
    let expected = member.state().await.unwrap();

    // No shutdown, so no compaction: the edits are only in change files.
    copy_dir(&data, &crashed);
    assert_eq!(change_files(&crashed), 3);

    let recovered = Installation::open(&crashed, Offline).await.unwrap();
    let state = recovered
        .member(member.map_id())
        .unwrap()
        .state()
        .await
        .unwrap();
    assert_eq!(state, expected);
    assert_eq!(state.systems.len(), 2);
    assert_eq!(state.connections.len(), 1);
    recovered.shutdown().await.unwrap();
    installation.shutdown().await.unwrap();
}

#[tokio::test]
async fn more_than_ten_change_files_are_compacted_without_changing_the_map() {
    let tmp = tempfile::tempdir().unwrap();
    let installation = Installation::open(tmp.path(), Offline).await.unwrap();
    let member = installation.create_map(name("Map")).await.unwrap();

    for i in 0..10 {
        member
            .put_system(System::new(SystemId(31000001 + i), Timestamp(1)))
            .await
            .unwrap();
    }
    assert_eq!(change_files(tmp.path()), 10);

    member
        .put_system(System::new(SystemId(31000011), Timestamp(1)))
        .await
        .unwrap();
    assert_eq!(change_files(tmp.path()), 0);
    let expected = member.state().await.unwrap();
    assert_eq!(expected.systems.len(), 11);
    installation.shutdown().await.unwrap();

    let reopened = Installation::open(tmp.path(), Offline).await.unwrap();
    assert_eq!(
        reopened
            .member(member.map_id())
            .unwrap()
            .state()
            .await
            .unwrap(),
        expected
    );
    reopened.shutdown().await.unwrap();
}

#[tokio::test]
async fn a_clean_shutdown_compacts_without_changing_the_map() {
    let tmp = tempfile::tempdir().unwrap();
    let installation = Installation::open(tmp.path(), Offline).await.unwrap();
    let member = installation.create_map(name("Map")).await.unwrap();
    add_two_connected_systems(&member, 31000001, 31000002).await;
    let expected = member.state().await.unwrap();
    assert_eq!(change_files(tmp.path()), 3);

    installation.shutdown().await.unwrap();
    assert_eq!(change_files(tmp.path()), 0);

    let reopened = Installation::open(tmp.path(), Offline).await.unwrap();
    assert_eq!(
        reopened
            .member(member.map_id())
            .unwrap()
            .state()
            .await
            .unwrap(),
        expected
    );
    reopened.shutdown().await.unwrap();
}

#[tokio::test]
async fn a_second_open_of_the_same_data_directory_fails_until_shutdown() {
    let tmp = tempfile::tempdir().unwrap();
    let installation = Installation::open(tmp.path(), Offline).await.unwrap();
    installation.create_map(name("Map")).await.unwrap();

    assert!(matches!(
        Installation::open(tmp.path(), Offline).await,
        Err(OpenError::Locked)
    ));

    installation.shutdown().await.unwrap();
    Installation::open(tmp.path(), Offline).await.unwrap();
}

#[tokio::test]
async fn data_with_a_newer_format_version_is_refused() {
    let tmp = tempfile::tempdir().unwrap();
    fs::write(
        tmp.path().join("installation.json"),
        r#"{ "format_version": 2, "characters": [], "settings": {} }"#,
    )
    .unwrap();

    assert!(matches!(
        Installation::open(tmp.path(), Offline).await,
        Err(OpenError::NewerFormat { found: 2, .. })
    ));
}

#[tokio::test]
async fn each_edit_sends_one_changed_with_the_new_heads() {
    let tmp = tempfile::tempdir().unwrap();
    let installation = Installation::open(tmp.path(), Offline).await.unwrap();
    let member = installation.create_map(name("Map")).await.unwrap();
    let mut status = member.status();

    let mut seen = Vec::new();
    member
        .put_system(System::new(SystemId(31000001), Timestamp(1)))
        .await
        .unwrap();
    seen.push(member.heads().await.unwrap());
    member.set_pinned(SystemId(31000001), true).await.unwrap();
    seen.push(member.heads().await.unwrap());
    member.rename(name("Renamed")).await.unwrap();
    seen.push(member.heads().await.unwrap());

    for heads in seen {
        assert_eq!(status.try_recv().unwrap(), Status::Changed { heads });
    }
    assert!(status.try_recv().is_err(), "one Changed per edit");
    installation.shutdown().await.unwrap();
}

#[tokio::test]
async fn an_edit_that_changes_nothing_or_fails_writes_and_sends_nothing() {
    let tmp = tempfile::tempdir().unwrap();
    let installation = Installation::open(tmp.path(), Offline).await.unwrap();
    let member = installation.create_map(name("Map")).await.unwrap();
    member.rename(name("Same")).await.unwrap();
    let mut status = member.status();
    let files = change_files(tmp.path());

    member.rename(name("Same")).await.unwrap();
    let refused = member.set_pinned(SystemId(31000001), true).await;

    assert!(matches!(
        refused,
        Err(MemberError::Edit(EditError::UnknownSystem(_)))
    ));
    assert!(status.try_recv().is_err());
    assert_eq!(change_files(tmp.path()), files);
    installation.shutdown().await.unwrap();
}

#[tokio::test]
async fn members_stop_after_shutdown() {
    let tmp = tempfile::tempdir().unwrap();
    let installation = Installation::open(tmp.path(), Offline).await.unwrap();
    let member = installation.create_map(name("Map")).await.unwrap();
    installation.shutdown().await.unwrap();

    assert!(matches!(member.state().await, Err(MemberError::Stopped)));
    assert!(installation.members().is_empty());
    assert!(installation.create_map(name("Late")).await.is_err());
}

#[tokio::test]
async fn settings_survive_shutdown_and_reopen() {
    let tmp = tempfile::tempdir().unwrap();
    let installation = Installation::open(tmp.path(), Offline).await.unwrap();
    assert_eq!(installation.settings(), Settings::default());
    let map_id = installation
        .create_map(name("Home"))
        .await
        .unwrap()
        .map_id();

    installation
        .update_settings(move |s| s.active_map = Some(map_id))
        .await
        .unwrap();
    assert_eq!(installation.settings().active_map, Some(map_id));
    installation.shutdown().await.unwrap();
    assert_eq!(installation.settings().active_map, Some(map_id));

    let reopened = Installation::open(tmp.path(), Offline).await.unwrap();
    assert_eq!(reopened.settings().active_map, Some(map_id));
    reopened.shutdown().await.unwrap();
}

/// So that none is lost when the app exits right after.
#[tokio::test]
async fn shutdown_waits_for_a_change_to_the_settings_that_is_being_written() {
    let tmp = tempfile::tempdir().unwrap();
    let installation = Installation::open(tmp.path(), Offline).await.unwrap();
    installation.create_map(name("Map")).await.unwrap();
    let (begin, begun) = tokio::sync::oneshot::channel();
    let (finish, finished) = std::sync::mpsc::channel();
    let slow_change = installation.update_settings(move |s| {
        begin.send(()).unwrap();
        finished.recv().unwrap();
        s.update_check_off = true;
    });
    let shutdown = async {
        begun.await.unwrap();
        installation.shutdown().await.unwrap();
        assert!(installation.settings().update_check_off);
    };
    let finish_during_shutdown = async {
        while !installation.members().is_empty() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        finish.send(()).unwrap();
    };
    let (changed, (), ()) = tokio::join!(slow_change, shutdown, finish_during_shutdown);
    changed.unwrap();
}

#[tokio::test]
async fn characters_survive_shutdown_and_reopen() {
    let tmp = tempfile::tempdir().unwrap();
    let installation = Installation::open(tmp.path(), Offline).await.unwrap();
    assert!(installation.characters().is_empty());

    installation
        .update_characters(|c| {
            c.push(Character {
                id: 7,
                name: "Seven".into(),
            })
        })
        .await
        .unwrap();
    let expected = vec![Character {
        id: 7,
        name: "Seven".into(),
    }];
    assert_eq!(installation.characters(), expected);
    installation.shutdown().await.unwrap();
    assert_eq!(installation.characters(), expected);
    assert!(matches!(
        installation.update_characters(|c| c.clear()).await,
        Err(SettingsError::ShutDown)
    ));

    let reopened = Installation::open(tmp.path(), Offline).await.unwrap();
    assert_eq!(reopened.characters(), expected);
    reopened.shutdown().await.unwrap();
}

#[tokio::test]
async fn settings_cant_be_changed_after_shutdown() {
    let tmp = tempfile::tempdir().unwrap();
    let installation = Installation::open(tmp.path(), Offline).await.unwrap();
    installation.shutdown().await.unwrap();

    assert!(matches!(
        installation.update_settings(|s| s.active_map = None).await,
        Err(SettingsError::ShutDown)
    ));
}

#[cfg(unix)]
#[tokio::test]
async fn a_new_maps_map_json_is_readable_only_by_its_owner() {
    use std::os::unix::fs::PermissionsExt;

    let tmp = tempfile::tempdir().unwrap();
    let installation = Installation::open(tmp.path(), Offline).await.unwrap();
    let member = installation.create_map(name("Map")).await.unwrap();

    let map_json = tmp
        .path()
        .join("maps")
        .join(member.map_id().to_string())
        .join("map.json");
    let mode = fs::metadata(map_json).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600);
    installation.shutdown().await.unwrap();
}

/// `app` keeps these in shared state and awaits them from any thread.
#[allow(dead_code)]
fn handles_and_their_futures_can_move_between_threads(installation: Installation, member: Member) {
    fn send_sync<T: Send + Sync>(_: &T) {}
    fn send<T: Send>(_: T) {}
    send_sync(&installation);
    send_sync(&member);
    send(installation.create_map(name("Map")));
    send(installation.shutdown());
    send(member.rename(name("Map")));
    send(member.state());
}
