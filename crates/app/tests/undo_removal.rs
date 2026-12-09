//! Undoing a cascade removal from its toast (#91, #84 §7): the "removed"
//! notice with its undo token, `undo_removal(token)`, and when the token
//! stops working.

use std::any::Any;
use std::path::Path;
use std::sync::{Arc, Mutex};

use polarized_app::topic::{MapView, Notice, ScanGroup, SignatureGroup, UiMapId};
use polarized_app::{ErrorKind, Login, Shell, Sink, UiEvent};
use polarized_esi::fake::{MemoryKeychain, NoBrowser};
use polarized_esi::{EsiConfig, SsoConfig};

const HOME: u32 = 31000709;
const A: u32 = 31000007;
const B: u32 = 31000023;
const C: u32 = 31000001;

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
}

fn offline_login() -> Login {
    Login {
        config: SsoConfig::eve("unused"),
        esi: EsiConfig::eve(),
        keychain: Arc::new(MemoryKeychain::default()),
        browser: Arc::new(NoBrowser),
    }
}

/// A map with HOME - A - B - C.
async fn chain(dir: &Path) -> (Shell<Recorder>, UiMapId) {
    let shell = Shell::open(dir, Recorder::default(), offline_login())
        .await
        .unwrap();
    let id = shell.create_map("Home".into()).await.unwrap();
    shell.add_home(id.clone(), HOME).await.unwrap();
    for (a, b) in [(HOME, A), (A, B), (B, C)] {
        shell.connect(id.clone(), a, b).await.unwrap();
    }
    (shell, id)
}

fn link(a: u32, b: u32) -> String {
    format!("{}:{}", a.min(b), a.max(b))
}

async fn view(shell: &Shell<Recorder>) -> MapView {
    shell.get_active_map_view().await.unwrap().map.unwrap()
}

fn shown(view: &MapView) -> Vec<u32> {
    view.systems.iter().map(|s| s.id).collect()
}

/// Removes connection `a`-`b` by hand and returns the undo token its
/// "removed" notice carries.
async fn remove(shell: &Shell<Recorder>, id: &UiMapId, a: u32, b: u32) -> u32 {
    shell
        .preview_connection_removal(id.clone(), link(a, b), None)
        .await
        .unwrap();
    shell.confirm_removal(id.clone()).await.unwrap();
    match shell.sink().all::<Notice>().last() {
        Some(Notice::Removed { token, .. }) => *token,
        other => panic!("expected a Removed notice, got {other:?}"),
    }
}

#[tokio::test]
async fn confirming_a_removal_sends_a_removed_notice_with_an_undo_token() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, id) = chain(tmp.path()).await;

    remove(&shell, &id, A, B).await;

    let notices = shell.sink().all::<Notice>();
    let Some(Notice::Removed {
        map_id,
        systems,
        connections,
        ..
    }) = notices.last()
    else {
        panic!("no Removed notice in {notices:?}");
    };
    assert_eq!(map_id, &id);
    assert_eq!((*systems, *connections), (2, 2));
    shell.shutdown().await;
}

#[tokio::test]
async fn undo_brings_back_everything_the_removal_took() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, id) = chain(tmp.path()).await;
    let before = view(&shell).await;
    let token = remove(&shell, &id, A, B).await;
    assert_eq!(shown(&view(&shell).await), [A, HOME]);

    shell.undo_removal(token).await.unwrap();

    assert_eq!(view(&shell).await, before);
    // A token works once.
    let again = shell.undo_removal(token).await.unwrap_err();
    assert_eq!(again.kind, ErrorKind::InvalidArgument);
    shell.shutdown().await;
}

#[tokio::test]
async fn the_x_on_a_claimed_signature_gets_the_toast_and_undo_writes_the_signature_back() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, id) = chain(tmp.path()).await;
    shell
        .set_signature(
            id.clone(),
            A,
            "ABC-123".into(),
            ScanGroup::Signature,
            SignatureGroup::Wormhole,
            None,
        )
        .await
        .unwrap();
    shell
        .set_wormhole(id.clone(), link(A, B), A, Some("ABC-123".into()), None)
        .await
        .unwrap();
    let before = view(&shell).await;

    shell
        .remove_signature(id.clone(), A, "ABC-123".into())
        .await
        .unwrap();
    shell.confirm_removal(id.clone()).await.unwrap();
    let Some(Notice::Removed { token, .. }) = shell.sink().all::<Notice>().last().cloned() else {
        panic!("no Removed notice");
    };
    assert_eq!(shown(&view(&shell).await), [A, HOME]);

    shell.undo_removal(token).await.unwrap();

    // The signature is back and leads to B again, with no other work.
    assert_eq!(view(&shell).await, before);
    shell.shutdown().await;
}

#[tokio::test]
async fn a_newer_removal_replaces_the_undo_record() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, id) = chain(tmp.path()).await;
    let older = remove(&shell, &id, B, C).await;
    let newer = remove(&shell, &id, A, B).await;
    assert_ne!(older, newer);

    let refused = shell.undo_removal(older).await.unwrap_err();
    assert_eq!(refused.kind, ErrorKind::InvalidArgument);
    assert_eq!(shown(&view(&shell).await), [A, HOME]);

    shell.undo_removal(newer).await.unwrap();
    // Only the newer removal comes back: C stays removed.
    assert_eq!(shown(&view(&shell).await), [A, B, HOME]);
    shell.shutdown().await;
}

#[tokio::test]
async fn switching_the_active_map_drops_the_undo_record() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, id) = chain(tmp.path()).await;
    let other = shell.create_map("Other".into()).await.unwrap();
    shell.set_active_map(id.clone()).await.unwrap();
    let token = remove(&shell, &id, A, B).await;

    shell.set_active_map(other).await.unwrap();
    shell.set_active_map(id.clone()).await.unwrap();

    let refused = shell.undo_removal(token).await.unwrap_err();
    assert_eq!(refused.kind, ErrorKind::InvalidArgument);
    assert_eq!(shown(&view(&shell).await), [A, HOME]);
    shell.shutdown().await;
}

#[tokio::test]
async fn quitting_drops_the_undo_record() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, id) = chain(tmp.path()).await;
    let token = remove(&shell, &id, A, B).await;
    shell.shutdown().await;
    drop(shell);

    let shell = Shell::open(tmp.path(), Recorder::default(), offline_login())
        .await
        .unwrap();

    let refused = shell.undo_removal(token).await.unwrap_err();
    assert_eq!(refused.kind, ErrorKind::InvalidArgument);
    assert_eq!(shown(&view(&shell).await), [A, HOME]);
    shell.shutdown().await;
}

#[tokio::test]
async fn setting_the_same_map_active_again_keeps_the_undo_record() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, id) = chain(tmp.path()).await;
    let token = remove(&shell, &id, A, B).await;

    shell.set_active_map(id.clone()).await.unwrap();

    shell.undo_removal(token).await.unwrap();
    // Ordered by ID, as in the view.
    assert_eq!(shown(&view(&shell).await), [C, A, B, HOME]);
    shell.shutdown().await;
}
