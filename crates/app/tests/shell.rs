//! The Rust side of the UI contract (ADR 0008), without a window: commands
//! called on a `Shell` and the topic pushes it sends.

use std::any::Any;
use std::path::Path;
use std::sync::{Arc, Mutex};

use polarized_app::topic::{self, MapEntry, UiMapId};
use polarized_app::{CommandError, ErrorKind, Login, Shell, Sink, UiEvent};
use polarized_esi::fake::{MemoryKeychain, NoBrowser};
use polarized_esi::{EsiConfig, SsoConfig};

/// Records every push, in order.
#[derive(Default)]
struct Recorder(Mutex<Vec<(&'static str, Box<dyn Any + Send>)>>);

impl Sink for Recorder {
    fn emit<E: UiEvent>(&self, event: &E) {
        self.0
            .lock()
            .unwrap()
            .push((E::NAME, Box::new(event.clone())));
    }
}

impl Recorder {
    /// Every push of `E` so far.
    fn all<E: UiEvent>(&self) -> Vec<E> {
        self.0
            .lock()
            .unwrap()
            .iter()
            .filter(|(name, _)| *name == E::NAME)
            .map(|(_, value)| value.downcast_ref::<E>().unwrap().clone())
            .collect()
    }

    fn last<E: UiEvent>(&self) -> Option<E> {
        self.all::<E>().pop()
    }

    fn clear(&self) {
        self.0.lock().unwrap().clear();
    }
}

async fn open(dir: &Path) -> Shell<Recorder> {
    let login = Login {
        config: SsoConfig::eve("unused"),
        esi: EsiConfig::eve(),
        keychain: Arc::new(MemoryKeychain::default()),
        browser: Arc::new(NoBrowser),
    };
    Shell::open(dir, Recorder::default(), login).await.unwrap()
}

fn names(maps: &topic::Maps) -> Vec<(&str, bool)> {
    maps.maps
        .iter()
        .map(|m| (m.name.as_str(), m.active))
        .collect()
}

fn entry<'a>(maps: &'a topic::Maps, id: &UiMapId) -> &'a MapEntry {
    maps.maps.iter().find(|m| &m.map_id == id).unwrap()
}

#[tokio::test]
async fn a_new_installation_has_no_maps_and_no_active_map() {
    let tmp = tempfile::tempdir().unwrap();
    let shell = open(tmp.path()).await;

    assert_eq!(shell.get_installation().active_map, None);
    assert!(shell.get_maps().maps.is_empty());
    assert!(shell.list_maps().is_empty());
    shell.shutdown().await;
}

#[tokio::test]
async fn creating_a_map_makes_it_active_and_pushes_both_topics_whole() {
    let tmp = tempfile::tempdir().unwrap();
    let shell = open(tmp.path()).await;

    let id = shell.create_map("Home chain".into()).await.unwrap();

    let installation = shell.sink().last::<topic::Installation>().unwrap();
    assert_eq!(installation.active_map, Some(id.clone()));
    let maps = shell.sink().last::<topic::Maps>().unwrap();
    assert_eq!(names(&maps), [("Home chain", true)]);
    assert_eq!(maps.maps[0].map_id, id);

    // A component mounting now gets the same values from `get_*`.
    assert_eq!(shell.get_installation(), installation);
    assert_eq!(shell.get_maps(), maps);
    shell.shutdown().await;
}

#[tokio::test]
async fn switching_moves_the_active_flag_and_each_push_lists_every_map() {
    let tmp = tempfile::tempdir().unwrap();
    let shell = open(tmp.path()).await;
    let home = shell.create_map("Home".into()).await.unwrap();
    let scratch = shell.create_map("Scratch".into()).await.unwrap();
    assert_eq!(shell.get_installation().active_map, Some(scratch.clone()));
    shell.sink().clear();

    shell.set_active_map(home.clone()).await.unwrap();

    let installation = shell.sink().last::<topic::Installation>().unwrap();
    assert_eq!(installation.active_map, Some(home.clone()));
    let maps = shell.sink().last::<topic::Maps>().unwrap();
    assert_eq!(names(&maps), [("Home", true), ("Scratch", false)]);
    assert_eq!(shell.list_maps(), maps.maps);
    shell.shutdown().await;
}

#[tokio::test]
async fn maps_are_listed_by_name_ignoring_case() {
    let tmp = tempfile::tempdir().unwrap();
    let shell = open(tmp.path()).await;
    for name in ["delta", "Bravo", "alpha", "Charlie"] {
        shell.create_map(name.into()).await.unwrap();
    }

    let listed: Vec<_> = shell.list_maps().into_iter().map(|m| m.name).collect();
    assert_eq!(listed, ["alpha", "Bravo", "Charlie", "delta"]);
    shell.shutdown().await;
}

#[tokio::test]
async fn renaming_pushes_the_maps_topic_with_the_new_name() {
    let tmp = tempfile::tempdir().unwrap();
    let shell = open(tmp.path()).await;
    let home = shell.create_map("Home".into()).await.unwrap();
    let other = shell.create_map("Other".into()).await.unwrap();
    shell.sink().clear();

    shell
        .rename_map(home.clone(), "Home chain".into())
        .await
        .unwrap();

    let maps = shell.sink().last::<topic::Maps>().unwrap();
    assert_eq!(entry(&maps, &home).name, "Home chain");
    assert_eq!(entry(&maps, &other).name, "Other");
    assert!(entry(&maps, &other).active, "renaming doesn't switch maps");
    shell.shutdown().await;
}

#[tokio::test]
async fn maps_and_the_active_map_survive_a_restart() {
    let tmp = tempfile::tempdir().unwrap();
    let shell = open(tmp.path()).await;
    let home = shell.create_map("Home".into()).await.unwrap();
    let scratch = shell.create_map("Scratch".into()).await.unwrap();
    shell.rename_map(scratch, "Renamed".into()).await.unwrap();
    shell.set_active_map(home.clone()).await.unwrap();
    let before = shell.get_maps();
    shell.shutdown().await;

    let reopened = open(tmp.path()).await;
    assert_eq!(reopened.get_maps(), before);
    assert_eq!(reopened.get_installation().active_map, Some(home));
    reopened.shutdown().await;
}

#[tokio::test]
async fn names_longer_than_64_utf8_bytes_or_empty_are_refused() {
    let tmp = tempfile::tempdir().unwrap();
    let shell = open(tmp.path()).await;

    // 22 three-byte characters: 66 bytes.
    for bad in [String::new(), "€".repeat(22)] {
        let err = shell.create_map(bad).await.unwrap_err();
        assert_eq!(err.kind, ErrorKind::InvalidArgument);
    }
    let id = shell.create_map("€".repeat(21)).await.unwrap();
    let err = shell.rename_map(id, "x".repeat(65)).await.unwrap_err();
    assert_eq!(err.kind, ErrorKind::InvalidArgument);
    assert_eq!(shell.list_maps()[0].name, "€".repeat(21));
    shell.shutdown().await;
}

#[tokio::test]
async fn commands_naming_an_unknown_or_malformed_map_id_fail_without_pushing() {
    let tmp = tempfile::tempdir().unwrap();
    let shell = open(tmp.path()).await;
    shell.create_map("Home".into()).await.unwrap();
    shell.sink().clear();

    let unknown = UiMapId::from("00000000000000000000000000000000".to_owned());
    let malformed = UiMapId::from("not a map".to_owned());
    let kind = |r: Result<(), CommandError>| r.unwrap_err().kind;

    assert_eq!(
        kind(shell.set_active_map(unknown.clone()).await),
        ErrorKind::UnknownMap
    );
    assert_eq!(
        kind(shell.rename_map(unknown, "X".into()).await),
        ErrorKind::UnknownMap
    );
    assert_eq!(
        kind(shell.set_active_map(malformed).await),
        ErrorKind::InvalidArgument
    );
    assert!(shell.sink().0.lock().unwrap().is_empty());
    shell.shutdown().await;
}

#[tokio::test]
async fn a_remembered_active_map_that_is_gone_falls_back_to_the_first_map() {
    let tmp = tempfile::tempdir().unwrap();
    let shell = open(tmp.path()).await;
    shell.create_map("Bravo".into()).await.unwrap();
    let alpha = shell.create_map("alpha".into()).await.unwrap();
    shell.set_active_map(alpha.clone()).await.unwrap();
    shell.shutdown().await;
    // The map directory goes away (as a later `leave` will do).
    std::fs::remove_dir_all(tmp.path().join("maps").join(alpha.as_str())).unwrap();

    let reopened = open(tmp.path()).await;
    let maps = reopened.get_maps();
    assert_eq!(names(&maps), [("Bravo", true)]);
    assert_eq!(
        reopened.get_installation().active_map,
        Some(maps.maps[0].map_id.clone())
    );
    reopened.shutdown().await;
}

#[tokio::test]
async fn commands_after_shutdown_fail_as_shut_down() {
    let tmp = tempfile::tempdir().unwrap();
    let shell = open(tmp.path()).await;
    shell.shutdown().await;

    let err = shell.create_map("Late".into()).await.unwrap_err();
    assert_eq!(err.kind, ErrorKind::ShutDown);
}
