//! Removing a connection from the Connection panel, previewed on the map
//! (#89, #84 §6): the preview in the view, Cancel, Keep ‹A› / Keep ‹B›,
//! and Remove.

use std::any::Any;
use std::path::Path;
use std::sync::{Arc, Mutex};

use polarized_app::topic::{
    KeepChoice, MapView, RemovalChoice, RemovalPreview, RemovalTrigger, ScanGroup, SignatureGroup,
    UiMapId,
};
use polarized_app::{ErrorKind, Login, Shell, Sink, UiEvent};
use polarized_esi::fake::{MemoryKeychain, NoBrowser};
use polarized_esi::{EsiConfig, SsoConfig};

const HOME: u32 = 31000709;
const A: u32 = 31000007;
const B: u32 = 31000023;
const C: u32 = 31000001;
const D: u32 = 31000002;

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

fn offline_login() -> Login {
    Login {
        config: SsoConfig::eve("unused"),
        esi: EsiConfig::eve(),
        keychain: Arc::new(MemoryKeychain::default()),
        browser: Arc::new(NoBrowser),
    }
}

/// A map with HOME - A - B - C, and B - D with D pinned.
async fn chain(dir: &Path) -> (Shell<Recorder>, UiMapId) {
    let shell = Shell::open(dir, Recorder::default(), offline_login())
        .await
        .unwrap();
    let id = shell.create_map("Home".into()).await.unwrap();
    shell.add_home(id.clone(), HOME).await.unwrap();
    for (a, b) in [(HOME, A), (A, B), (B, C), (B, D)] {
        shell.connect(id.clone(), a, b).await.unwrap();
    }
    shell.pin_system(id.clone(), D).await.unwrap();
    (shell, id)
}

fn link(a: u32, b: u32) -> String {
    format!("{}:{}", a.min(b), a.max(b))
}

/// Claims `sig` in `system` for `system`'s wormhole of connection `a`-`b`.
async fn claim(shell: &Shell<Recorder>, id: &UiMapId, system: u32, other: u32, sig: &str) {
    shell
        .set_signature(
            id.clone(),
            system,
            sig.into(),
            ScanGroup::Signature,
            SignatureGroup::Wormhole,
            None,
        )
        .await
        .unwrap();
    shell
        .claim_signature(id.clone(), link(system, other), system, Some(sig.into()))
        .await
        .unwrap();
}

async fn view(shell: &Shell<Recorder>) -> MapView {
    shell.get_active_map_view().await.unwrap().map.unwrap()
}

fn shown(view: &MapView) -> Vec<u32> {
    view.systems.iter().map(|s| s.id).collect()
}

#[tokio::test]
async fn the_preview_shows_what_goes_and_cancel_leaves_the_map_untouched() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, id) = chain(tmp.path()).await;
    claim(&shell, &id, A, B, "ABC-123").await;
    let before = view(&shell).await;
    assert_eq!(before.removal, None);

    shell
        .preview_connection_removal(id.clone(), link(A, B), None)
        .await
        .unwrap();

    let previewed = view(&shell).await;
    assert_eq!(
        previewed.removal,
        Some(RemovalPreview {
            connection: link(A, B),
            from: A,
            to: B,
            sig_id: Some("ABC-123".into()),
            systems: vec![C, B],
            // Ordered by ID, as in the view.
            connections: vec![link(B, C), link(B, D), link(A, B)],
            lone_pins: vec![D],
            keep: None,
            paste: None,
            repoint: None,
            trigger: RemovalTrigger::Connection {
                connection: link(A, B)
            },
        })
    );
    // Nothing is written by a preview.
    assert_eq!(
        MapView {
            removal: None,
            ..previewed
        },
        before
    );

    shell.cancel_removal(id.clone()).await.unwrap();
    assert_eq!(view(&shell).await, before);
    shell.shutdown().await;
}

#[tokio::test]
async fn remove_hides_what_the_preview_showed_and_deletes_the_kept_ends_signature() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, id) = chain(tmp.path()).await;
    claim(&shell, &id, A, B, "ABC-123").await;
    claim(&shell, &id, B, A, "XYZ-987").await;
    shell
        .preview_connection_removal(id.clone(), link(A, B), None)
        .await
        .unwrap();

    shell
        .confirm_removal(id.clone(), RemovalChoice::Remove)
        .await
        .unwrap();

    let after = view(&shell).await;
    assert_eq!(after.removal, None);
    // D stays, pinned, as an island.
    assert_eq!(shown(&after), vec![D, A, HOME]);
    assert_eq!(
        after
            .connections
            .iter()
            .map(|c| c.id.clone())
            .collect::<Vec<_>>(),
        vec![link(HOME, A)]
    );
    let a = after.systems.iter().find(|s| s.id == A).unwrap();
    assert!(
        a.signatures.is_empty(),
        "R's signature in the kept end goes"
    );

    // B's signature is kept, hidden with B: it is back when B is.
    shell.connect(id.clone(), A, B).await.unwrap();
    let back = view(&shell).await;
    let b = back.systems.iter().find(|s| s.id == B).unwrap();
    assert_eq!(b.signatures.len(), 1);
    shell.shutdown().await;
}

#[tokio::test]
async fn remove_without_a_preview_is_refused() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, id) = chain(tmp.path()).await;
    let err = shell
        .confirm_removal(id.clone(), RemovalChoice::Remove)
        .await
        .unwrap_err();
    assert_eq!(err.kind, ErrorKind::InvalidArgument);
    let err = shell
        .preview_connection_removal(id.clone(), link(HOME, C), None)
        .await
        .unwrap_err();
    assert_eq!(err.kind, ErrorKind::InvalidArgument, "no such connection");
    shell.shutdown().await;
}

#[tokio::test]
async fn with_no_home_reached_each_keep_choice_previews_and_confirms() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, id) = chain(tmp.path()).await;
    // A pair no home reaches.
    let e: u32 = 31000003;
    let f: u32 = 31000004;
    shell.connect(id.clone(), e, f).await.unwrap();

    shell
        .preview_connection_removal(id.clone(), link(e, f), None)
        .await
        .unwrap();
    let asking = view(&shell).await.removal.unwrap();
    assert_eq!(
        asking.keep,
        Some(KeepChoice {
            ends: [e, f],
            kept: None
        })
    );
    assert!(asking.systems.is_empty());

    shell
        .preview_connection_removal(id.clone(), link(e, f), Some(f))
        .await
        .unwrap();
    let keep_f = view(&shell).await.removal.unwrap();
    assert_eq!(
        keep_f.keep,
        Some(KeepChoice {
            ends: [e, f],
            kept: Some(f)
        })
    );
    assert_eq!((keep_f.from, keep_f.to), (f, e));
    assert_eq!(keep_f.systems, vec![e]);

    shell
        .preview_connection_removal(id.clone(), link(e, f), Some(e))
        .await
        .unwrap();
    assert_eq!(view(&shell).await.removal.unwrap().systems, vec![f]);

    shell
        .confirm_removal(id.clone(), RemovalChoice::Keep(e))
        .await
        .unwrap();
    let after = view(&shell).await;
    assert!(shown(&after).contains(&e), "kept end stays, as an island");
    assert!(!shown(&after).contains(&f));
    shell.shutdown().await;
}

#[tokio::test]
async fn the_selection_is_cleared_when_its_system_is_removed() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, id) = chain(tmp.path()).await;
    shell.select_system(id.clone(), Some(C)).await.unwrap();
    shell
        .preview_connection_removal(id.clone(), link(A, B), None)
        .await
        .unwrap();

    shell
        .confirm_removal(id.clone(), RemovalChoice::Remove)
        .await
        .unwrap();
    assert_eq!(view(&shell).await.selected, None);

    // Bringing C back doesn't select it again.
    shell.connect(id.clone(), A, B).await.unwrap();
    shell.connect(id.clone(), B, C).await.unwrap();
    assert!(shown(&view(&shell).await).contains(&C));
    assert_eq!(view(&shell).await.selected, None);
    shell.shutdown().await;
}

#[tokio::test]
async fn the_selection_stays_when_its_system_survives() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, id) = chain(tmp.path()).await;
    shell.select_system(id.clone(), Some(A)).await.unwrap();
    shell
        .preview_connection_removal(id.clone(), link(A, B), None)
        .await
        .unwrap();
    shell
        .confirm_removal(id.clone(), RemovalChoice::Remove)
        .await
        .unwrap();
    assert_eq!(view(&shell).await.selected, Some(A));
    shell.shutdown().await;
}

/// HOME - A - B - C, B - D with D pinned, and E - F, which no home reaches.
const E: u32 = 31000003;
const F: u32 = 31000004;

async fn with_island(dir: &Path) -> (Shell<Recorder>, UiMapId) {
    let (shell, id) = chain(dir).await;
    shell.connect(id.clone(), E, F).await.unwrap();
    (shell, id)
}

#[tokio::test]
async fn keep_confirms_the_chosen_end_in_one_call() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, id) = with_island(tmp.path()).await;
    shell
        .preview_connection_removal(id.clone(), link(E, F), None)
        .await
        .unwrap();

    shell
        .confirm_removal(id.clone(), RemovalChoice::Keep(F))
        .await
        .unwrap();

    let after = view(&shell).await;
    assert_eq!(after.removal, None);
    assert!(shown(&after).contains(&F), "the kept end stays");
    assert!(!shown(&after).contains(&E));
    shell.shutdown().await;
}
