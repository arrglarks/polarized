//! The `active_map_view` topic and the map edits behind it (#41): homes,
//! pins, labels and connections, resolved through static data in Rust.

use std::any::Any;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use polarized_app::topic::{self, ActiveMapView, MapView, Notice, SystemCard, UiMapId};
use polarized_app::{ErrorKind, Login, OpenOptions, Shell, Sink, UiEvent};
use polarized_esi::fake::{MemoryKeychain, NoBrowser};
use polarized_esi::{EsiConfig, SsoConfig};

const J123555: u32 = 31000709; // C2, statics E545 (to null) and N062 (to C5)
const J105443: u32 = 31000007; // C1, static Z060
const J222914: u32 = 31000023; // C1 pulsar
const JITA: u32 = 30000142;

const SCAN: &str = "ABC-123\tCosmic Signature\tWormhole\t\t0.0%\t4.72 AU\n";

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
    fn all<E: UiEvent>(&self) -> Vec<E> {
        self.0
            .lock()
            .unwrap()
            .iter()
            .filter(|(name, _)| *name == E::NAME)
            .map(|(_, value)| value.downcast_ref::<E>().unwrap().clone())
            .collect()
    }

    fn clear(&self) {
        self.0.lock().unwrap().clear();
    }
}

/// No character logs in here.
fn offline_login() -> Login {
    Login {
        config: SsoConfig::eve("unused"),
        esi: EsiConfig::eve(),
        keychain: Arc::new(MemoryKeychain::default()),
        browser: Arc::new(NoBrowser),
    }
}

async fn open(dir: &Path) -> Shell<Recorder> {
    Shell::open(dir, Recorder::default(), offline_login())
        .await
        .unwrap()
}

/// A shell with a map called "Home" that is active.
async fn with_map(dir: &Path) -> (Shell<Recorder>, UiMapId) {
    let shell = open(dir).await;
    let id = shell.create_map("Home".into()).await.unwrap();
    (shell, id)
}

async fn view(shell: &Shell<Recorder>) -> MapView {
    shell.get_active_map_view().await.unwrap().map.unwrap()
}

fn card(view: &MapView, id: u32) -> &SystemCard {
    view.systems.iter().find(|s| s.id == id).unwrap()
}

fn ids(view: &MapView) -> Vec<u32> {
    view.systems.iter().map(|s| s.id).collect()
}

fn links(view: &MapView) -> Vec<(u32, u32, bool)> {
    view.connections
        .iter()
        .map(|c| (c.a, c.b, c.collapsed))
        .collect()
}

/// Waits until `done` holds for the recorded `active_map_view` pushes.
async fn wait_for_views(shell: &Shell<Recorder>, done: impl Fn(&[ActiveMapView]) -> bool) {
    let start = Instant::now();
    while !done(&shell.sink().all::<ActiveMapView>()) {
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "timed out waiting for active_map_view pushes"
        );
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

#[tokio::test]
async fn without_maps_the_view_is_empty() {
    let tmp = tempfile::tempdir().unwrap();
    let shell = open(tmp.path()).await;

    assert_eq!(shell.get_active_map_view().await.unwrap().map, None);
    shell.shutdown().await;
}

#[tokio::test]
async fn a_new_map_has_no_systems() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, id) = with_map(tmp.path()).await;

    let view = view(&shell).await;
    assert_eq!(view.map_id, id);
    assert_eq!(view.name, "Home");
    assert!(view.homes.is_empty());
    assert!(view.systems.is_empty());
    assert!(view.connections.is_empty());
    shell.shutdown().await;
}

#[tokio::test]
async fn a_chain_built_by_hand_survives_a_restart() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, id) = with_map(tmp.path()).await;

    shell.add_home(id.clone(), J123555).await.unwrap();
    shell.connect(id.clone(), J123555, J105443).await.unwrap();
    shell.connect(id.clone(), J105443, JITA).await.unwrap();

    let before = view(&shell).await;
    assert_eq!(before.homes, [J123555]);
    assert_eq!(ids(&before), [JITA, J105443, J123555]);
    assert_eq!(
        links(&before),
        [(JITA, J105443, false), (J105443, J123555, false)]
    );
    assert!(card(&before, J123555).home);
    assert!(!card(&before, JITA).home);
    shell.shutdown().await;

    let reopened = open(tmp.path()).await;
    assert_eq!(view(&reopened).await, before);
    reopened.shutdown().await;
}

#[tokio::test]
async fn cards_show_what_static_data_says_about_each_system() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, id) = with_map(tmp.path()).await;
    shell.add_home(id.clone(), J123555).await.unwrap();
    shell.pin_system(id.clone(), J222914).await.unwrap();
    shell.pin_system(id.clone(), JITA).await.unwrap();

    let view = view(&shell).await;
    let j = card(&view, J123555);
    assert_eq!(j.name, "J123555");
    assert_eq!(j.class.as_deref(), Some("C2"));
    assert_eq!(j.region.as_deref(), Some("B-R00007"));
    let statics: Vec<_> = j
        .statics
        .iter()
        .map(|s| (s.code.as_str(), s.class.as_deref()))
        .collect();
    assert_eq!(statics, [("E545", Some("NS")), ("N062", Some("C5"))]);
    assert_eq!(j.effect, None);

    assert_eq!(card(&view, J222914).effect.as_deref(), Some("Pulsar"));
    let jita = card(&view, JITA);
    assert_eq!(jita.name, "Jita");
    assert_eq!(jita.class.as_deref(), Some("HS"));
    assert_eq!(jita.region.as_deref(), Some("The Forge"));
    assert!(jita.statics.is_empty());
    shell.shutdown().await;
}

#[tokio::test]
async fn homes_keep_their_list_order_and_the_last_one_cannot_be_removed() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, id) = with_map(tmp.path()).await;
    shell.add_home(id.clone(), J123555).await.unwrap();
    shell.add_home(id.clone(), J105443).await.unwrap();
    assert_eq!(view(&shell).await.homes, [J123555, J105443]);

    shell.remove_home(id.clone(), J123555).await.unwrap();
    let v = view(&shell).await;
    assert_eq!(v.homes, [J105443]);
    // No longer a home, not pinned and not connected: off the view.
    assert_eq!(ids(&v), [J105443]);

    let err = shell.remove_home(id.clone(), J105443).await.unwrap_err();
    assert_eq!(err.kind, ErrorKind::InvalidArgument);
    assert_eq!(view(&shell).await.homes, [J105443]);
    shell.shutdown().await;
}

#[tokio::test]
async fn a_paste_after_removing_the_selected_home_off_the_view_asks_for_a_system() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, id) = with_map(tmp.path()).await;
    shell.add_home(id.clone(), J123555).await.unwrap();
    shell.add_home(id.clone(), J105443).await.unwrap();
    shell
        .select_system(id.clone(), Some(J123555))
        .await
        .unwrap();

    shell.remove_home(id.clone(), J123555).await.unwrap();
    let shown = view(&shell).await;
    assert_eq!(ids(&shown), [J105443]);
    assert_eq!(shown.selected, None);

    // Ctrl+V, naming the system the view shows as selected: none.
    shell
        .paste_scan(id.clone(), shown.selected, SCAN.into())
        .await
        .unwrap();
    assert_eq!(
        shell.sink().all::<Notice>(),
        [Notice::PasteIgnored {
            reason: "select a system first".into()
        }]
    );
    shell.shutdown().await;
}

#[tokio::test]
async fn removing_the_selected_home_keeps_it_selected_while_it_stays_on_the_view() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, id) = with_map(tmp.path()).await;
    shell.add_home(id.clone(), J123555).await.unwrap();
    shell.add_home(id.clone(), J105443).await.unwrap();
    shell.pin_system(id.clone(), J123555).await.unwrap();
    shell
        .select_system(id.clone(), Some(J123555))
        .await
        .unwrap();

    shell.remove_home(id.clone(), J123555).await.unwrap();
    assert_eq!(view(&shell).await.selected, Some(J123555));
    shell.shutdown().await;
}

#[tokio::test]
async fn pinning_keeps_an_unconnected_system_on_the_view() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, id) = with_map(tmp.path()).await;
    shell.pin_system(id.clone(), JITA).await.unwrap();
    assert!(card(&view(&shell).await, JITA).pinned);

    shell.unpin_system(id.clone(), JITA).await.unwrap();
    assert!(view(&shell).await.systems.is_empty());

    // A connected system stays when unpinned.
    shell.pin_system(id.clone(), JITA).await.unwrap();
    shell.connect(id.clone(), JITA, J105443).await.unwrap();
    shell.unpin_system(id.clone(), JITA).await.unwrap();
    assert!(!card(&view(&shell).await, JITA).pinned);
    shell.shutdown().await;
}

#[tokio::test]
async fn labels_and_notes_are_kept_when_the_system_is_connected_later() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, id) = with_map(tmp.path()).await;
    shell.pin_system(id.clone(), J105443).await.unwrap();

    shell
        .set_label(id.clone(), J105443, Some("Staging".into()))
        .await
        .unwrap();
    shell
        .set_notes(id.clone(), J105443, Some("Ask before rolling".into()))
        .await
        .unwrap();
    shell.connect(id.clone(), J123555, J105443).await.unwrap();

    let v = view(&shell).await;
    let c = card(&v, J105443);
    assert_eq!(c.label.as_deref(), Some("Staging"));
    assert_eq!(c.notes.as_deref(), Some("Ask before rolling"));
    assert!(c.pinned, "connecting doesn't unpin");

    // Blank text clears one, and leaves the other.
    shell
        .set_label(id.clone(), J105443, Some("  ".into()))
        .await
        .unwrap();
    let v = view(&shell).await;
    assert_eq!(card(&v, J105443).label, None);
    assert_eq!(
        card(&v, J105443).notes.as_deref(),
        Some("Ask before rolling")
    );
    shell.set_notes(id.clone(), J105443, None).await.unwrap();
    assert_eq!(card(&view(&shell).await, J105443).notes, None);
    shell.shutdown().await;
}

#[tokio::test]
async fn edits_naming_bad_systems_or_maps_are_refused() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, id) = with_map(tmp.path()).await;
    let kind = |r: Result<(), polarized_app::CommandError>| r.unwrap_err().kind;

    assert_eq!(
        kind(shell.add_home(id.clone(), 12345).await),
        ErrorKind::InvalidArgument
    );
    assert_eq!(
        kind(shell.connect(id.clone(), JITA, JITA).await),
        ErrorKind::InvalidArgument
    );
    assert_eq!(
        kind(shell.set_label(id.clone(), JITA, None).await),
        ErrorKind::InvalidArgument,
        "Jita isn't on the map"
    );
    let unknown = UiMapId::from("00000000000000000000000000000000".to_owned());
    assert_eq!(
        kind(shell.pin_system(unknown, JITA).await),
        ErrorKind::UnknownMap
    );
    assert!(view(&shell).await.systems.is_empty());
    shell.shutdown().await;
}

#[tokio::test]
async fn every_edit_naming_a_system_static_data_doesnt_know_is_refused_alike() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, id) = with_map(tmp.path()).await;
    let bad = 12345;
    let results = [
        ("add_home", shell.add_home(id.clone(), bad).await),
        ("remove_home", shell.remove_home(id.clone(), bad).await),
        ("pin_system", shell.pin_system(id.clone(), bad).await),
        ("unpin_system", shell.unpin_system(id.clone(), bad).await),
        ("set_label", shell.set_label(id.clone(), bad, None).await),
        ("set_notes", shell.set_notes(id.clone(), bad, None).await),
        ("connect", shell.connect(id.clone(), JITA, bad).await),
        (
            "select_system",
            shell.select_system(id.clone(), Some(bad)).await.map(|_| ()),
        ),
        (
            "add_signature",
            shell
                .add_signature(
                    id.clone(),
                    bad,
                    "ABC-123".into(),
                    topic::ScanGroup::Signature,
                    topic::SignatureGroup::Wormhole,
                    None,
                )
                .await,
        ),
        (
            "remove_signatures",
            shell
                .remove_signatures(id.clone(), bad, vec!["ABC-123".into()])
                .await,
        ),
        (
            "set_hole_type",
            shell
                .set_hole_type(id.clone(), format!("{bad}:{JITA}"), bad, None)
                .await,
        ),
    ];

    for (command, result) in results {
        let err = result.expect_err(command);
        assert_eq!(err.kind, ErrorKind::InvalidArgument, "{command}");
        assert_eq!(
            err.message, "there is no solar system with ID 12345",
            "{command}"
        );
    }
    shell.shutdown().await;
}

#[tokio::test]
async fn system_search_finds_systems_by_name_prefix() {
    let tmp = tempfile::tempdir().unwrap();
    let shell = open(tmp.path()).await;

    let hits = shell.search_systems("jita".into());
    assert_eq!(hits[0].id, JITA);
    assert_eq!(hits[0].name, "Jita");
    assert_eq!(hits[0].class.as_deref(), Some("HS"));
    assert_eq!(hits[0].region.as_deref(), Some("The Forge"));

    assert!(shell.search_systems("J1".into()).len() <= 20);
    assert!(shell.search_systems("  ".into()).is_empty());
    shell.shutdown().await;
}

#[tokio::test]
async fn an_edit_is_pushed_at_once() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, id) = with_map(tmp.path()).await;
    wait_for_views(&shell, |v| !v.is_empty()).await;
    tokio::time::sleep(Duration::from_millis(150)).await;
    shell.sink().clear();

    shell.pin_system(id.clone(), JITA).await.unwrap();
    let start = Instant::now();
    wait_for_views(&shell, |v| !v.is_empty()).await;

    assert!(start.elapsed() < Duration::from_millis(100));
    let pushed = shell.sink().all::<ActiveMapView>().pop().unwrap();
    assert_eq!(ids(pushed.map.as_ref().unwrap()), [JITA]);
    shell.shutdown().await;
}

#[tokio::test]
async fn a_burst_of_edits_is_combined_into_at_most_two_pushes() {
    let tmp = tempfile::tempdir().unwrap();
    let shell = Shell::open_with(
        tmp.path(),
        Recorder::default(),
        offline_login(),
        OpenOptions {
            combine_window: Duration::from_secs(1),
            ..OpenOptions::default()
        },
    )
    .await
    .unwrap();
    let id = shell.create_map("Home".into()).await.unwrap();
    wait_for_views(&shell, |v| !v.is_empty()).await;
    tokio::time::sleep(Duration::from_millis(1100)).await;
    shell.sink().clear();

    let systems = [
        J123555, J105443, J222914, JITA, 30000144, 30000145, 30001363, 30002780, 30000143, 31000001,
    ];
    for system in systems {
        shell.pin_system(id.clone(), system).await.unwrap();
    }
    wait_for_views(&shell, |v| {
        v.last()
            .and_then(|v| v.map.as_ref())
            .map(|m| m.systems.len())
            == Some(10)
    })
    .await;
    tokio::time::sleep(Duration::from_millis(1100)).await;

    let pushes = shell.sink().all::<ActiveMapView>();
    assert!(pushes.len() <= 2, "{} pushes", pushes.len());
    assert_eq!(
        pushes.last().unwrap(),
        &shell.get_active_map_view().await.unwrap()
    );
    shell.shutdown().await;
}

#[tokio::test]
async fn switching_maps_pushes_the_new_active_map_view() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, home) = with_map(tmp.path()).await;
    shell.pin_system(home.clone(), JITA).await.unwrap();
    let other = shell.create_map("Other".into()).await.unwrap();
    wait_for_views(&shell, |v| {
        v.last().and_then(|v| v.map.as_ref()).map(|m| &m.map_id) == Some(&other)
    })
    .await;

    shell.set_active_map(home.clone()).await.unwrap();
    wait_for_views(&shell, |v| {
        v.last().and_then(|v| v.map.as_ref()).map(|m| &m.map_id) == Some(&home)
    })
    .await;
    let last = shell.sink().all::<ActiveMapView>().pop().unwrap();
    assert_eq!(ids(last.map.as_ref().unwrap()), [JITA]);
    shell.shutdown().await;
}

#[tokio::test]
async fn edits_to_a_map_that_isnt_active_push_no_view() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, home) = with_map(tmp.path()).await;
    let other = shell.create_map("Other".into()).await.unwrap();
    wait_for_views(&shell, |v| {
        v.last().and_then(|v| v.map.as_ref()).map(|m| &m.map_id) == Some(&other)
    })
    .await;
    tokio::time::sleep(Duration::from_millis(150)).await;
    shell.sink().clear();

    shell.pin_system(home, JITA).await.unwrap();
    tokio::time::sleep(Duration::from_millis(250)).await;

    assert!(shell.sink().all::<ActiveMapView>().is_empty());
    shell.shutdown().await;
}
