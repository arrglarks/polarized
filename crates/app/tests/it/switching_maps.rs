//! Switching maps while the disk is slow or refuses to save (#638): the
//! picked map is the active one at once, and remembered afterwards.

use std::path::Path;
use std::sync::Arc;

use crate::common::kill_world::released;
use crate::common::{Recorder, eventually, offline_login};
use polarized_app::topic::{self, Notice, UiMapId};
use polarized_app::{CommandError, ErrorKind, Shell};
use tokio::task::JoinHandle;

type Switching = JoinHandle<Result<(), CommandError>>;

async fn open(dir: &Path) -> Arc<Shell<Recorder>> {
    let shell = Shell::open(dir, Recorder::default(), offline_login()).await;
    Arc::new(shell.unwrap())
}

/// Picks `map`, without waiting for the command's answer.
fn pick(shell: &Arc<Shell<Recorder>>, map: &UiMapId) -> Switching {
    let (shell, map) = (shell.clone(), map.clone());
    tokio::spawn(async move { shell.set_active_map(map).await })
}

/// The active map, as the `maps` topic last pushed says.
fn pushed_active(shell: &Shell<Recorder>) -> Option<UiMapId> {
    let maps = shell.sink().last::<topic::Maps>()?.maps;
    maps.into_iter().find(|m| m.active).map(|m| m.map_id)
}

async fn active_is_pushed(shell: &Shell<Recorder>, map: &UiMapId) {
    eventually("the picked map to be pushed as active", || async {
        (pushed_active(shell).as_ref() == Some(map)).then_some(())
    })
    .await;
}

/// Shuts `shell` down and says which map is active once it is opened again.
async fn active_after_restart(shell: Arc<Shell<Recorder>>, dir: &Path) -> Option<UiMapId> {
    shell.shutdown().await;
    drop(shell);
    released(dir).await;
    let reopened = open(dir).await;
    let active = reopened.get_installation().active_map;
    reopened.shutdown().await;
    active
}

#[tokio::test]
async fn the_picked_map_is_active_before_the_choice_is_saved() {
    let tmp = tempfile::tempdir().unwrap();
    let shell = open(tmp.path()).await;
    let home = shell.create_map("Home".into()).await.unwrap();
    shell.create_map("Alt".into()).await.unwrap();

    let held = shell.hold_saves().await;
    let switching = pick(&shell, &home);
    active_is_pushed(&shell, &home).await;
    assert!(!switching.is_finished(), "the save is held up");

    drop(held);
    switching.await.unwrap().unwrap();
    shell.shutdown().await;
}

#[tokio::test]
async fn a_second_switch_applies_while_the_first_is_being_saved_and_is_remembered() {
    let tmp = tempfile::tempdir().unwrap();
    let shell = open(tmp.path()).await;
    let home = shell.create_map("Home".into()).await.unwrap();
    let alt = shell.create_map("Alt".into()).await.unwrap();
    shell.create_map("Third".into()).await.unwrap();

    let held = shell.hold_saves().await;
    let first = pick(&shell, &home);
    active_is_pushed(&shell, &home).await;
    let second = pick(&shell, &alt);
    active_is_pushed(&shell, &alt).await;
    assert!(!first.is_finished(), "the save is held up");

    drop(held);
    first.await.unwrap().unwrap();
    second.await.unwrap().unwrap();
    assert_eq!(active_after_restart(shell, tmp.path()).await, Some(alt));
}

#[tokio::test]
async fn a_switch_that_can_t_be_saved_stays_with_a_notice_until_a_restart() {
    let tmp = tempfile::tempdir().unwrap();
    let shell = open(tmp.path()).await;
    let home = shell.create_map("Home".into()).await.unwrap();
    let alt = shell.create_map("Alt".into()).await.unwrap();
    shell.sink().clear();

    // Fails the writes to the settings, on every OS and as root too.
    let blocker = tmp.path().join("installation.json.tmp");
    std::fs::create_dir(&blocker).unwrap();
    shell.set_active_map(home.clone()).await.unwrap();

    assert_eq!(pushed_active(&shell), Some(home.clone()));
    assert_eq!(shell.get_installation().active_map, Some(home));
    let notices = shell.sink().all::<Notice>();
    let [Notice::BackgroundFailure { message }] = &notices[..] else {
        panic!("not one failure: {notices:?}");
    };
    assert!(
        message.starts_with("the map you switched to couldn't be remembered as active: "),
        "{message}"
    );

    std::fs::remove_dir(&blocker).unwrap();
    assert_eq!(active_after_restart(shell, tmp.path()).await, Some(alt));
}

/// Leaving can take seconds, while the peers are told (#638).
#[tokio::test]
async fn a_map_that_is_being_left_can_t_be_picked() {
    let tmp = tempfile::tempdir().unwrap();
    let shell = open(tmp.path()).await;
    let home = shell.create_map("Home".into()).await.unwrap();
    shell.create_map("Alt".into()).await.unwrap();
    let third = shell.create_map("Third".into()).await.unwrap();

    let (left, picked) = tokio::join!(shell.leave_map(home.clone()), async {
        // Leaving has begun by the next time this runs, and needs many more
        // turns to finish.
        tokio::task::yield_now().await;
        assert_eq!(shell.list_maps().len(), 3, "still being left");
        shell.set_active_map(home.clone()).await
    });
    assert_eq!(picked.unwrap_err().kind, ErrorKind::UnknownMap);
    left.unwrap();
    assert_eq!(shell.get_installation().active_map, Some(third));
    shell.shutdown().await;
}

#[tokio::test]
async fn leaving_the_picked_map_while_the_switch_is_being_saved_remembers_the_next_one() {
    let tmp = tempfile::tempdir().unwrap();
    let shell = open(tmp.path()).await;
    let home = shell.create_map("Home".into()).await.unwrap();
    let alt = shell.create_map("Alt".into()).await.unwrap();
    shell.create_map("Third".into()).await.unwrap();

    let held = shell.hold_saves().await;
    let switching = pick(&shell, &home);
    active_is_pushed(&shell, &home).await;
    let leaving = tokio::spawn({
        let shell = shell.clone();
        async move { shell.leave_map(home).await }
    });
    // The first in the switcher.
    active_is_pushed(&shell, &alt).await;

    drop(held);
    switching.await.unwrap().unwrap();
    leaving.await.unwrap().unwrap();
    assert_eq!(active_after_restart(shell, tmp.path()).await, Some(alt));
}

#[tokio::test]
async fn a_switch_while_leaving_a_map_is_being_saved_is_remembered() {
    let tmp = tempfile::tempdir().unwrap();
    let shell = open(tmp.path()).await;
    let home = shell.create_map("Home".into()).await.unwrap();
    let alt = shell.create_map("Alt".into()).await.unwrap();
    let third = shell.create_map("Third".into()).await.unwrap();

    let held = shell.hold_saves().await;
    let leaving = tokio::spawn({
        let shell = shell.clone();
        async move { shell.leave_map(third).await }
    });
    active_is_pushed(&shell, &alt).await;
    let switching = pick(&shell, &home);
    active_is_pushed(&shell, &home).await;

    drop(held);
    leaving.await.unwrap().unwrap();
    switching.await.unwrap().unwrap();
    assert_eq!(active_after_restart(shell, tmp.path()).await, Some(home));
}

#[tokio::test]
async fn a_switch_while_a_new_map_is_being_saved_as_active_is_remembered() {
    let tmp = tempfile::tempdir().unwrap();
    let shell = open(tmp.path()).await;
    let home = shell.create_map("Home".into()).await.unwrap();

    let held = shell.hold_saves().await;
    let creating = tokio::spawn({
        let shell = shell.clone();
        async move { shell.create_map("Alt".into()).await }
    });
    eventually("the new map to be pushed as active", || async {
        (pushed_active(&shell)? != home).then_some(())
    })
    .await;
    let switching = pick(&shell, &home);
    active_is_pushed(&shell, &home).await;

    drop(held);
    creating.await.unwrap().unwrap();
    switching.await.unwrap().unwrap();
    assert_eq!(shell.get_installation().active_map, Some(home.clone()));
    assert_eq!(active_after_restart(shell, tmp.path()).await, Some(home));
}
