//! Removing a connection from the Connection panel, previewed on the map
//! (#89, #752): the preview in the view, Cancel and Remove, which takes only
//! that connection.

use std::path::Path;

use crate::common::{Recorder, offline_login};
use polarized_app::topic::{
    MapView, RemovalChoice, RemovalPreview, RemovalTrigger, ScanGroup, SignatureGroup, UiMapId,
};
use polarized_app::{ErrorKind, Shell};

const HOME: u32 = 31000709;
const A: u32 = 31000007;
const B: u32 = 31000023;
const C: u32 = 31000001;
const D: u32 = 31000002;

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
        .add_signature(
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
        .preview_connection_removal(id.clone(), link(A, B))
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
            systems: vec![],
            connections: vec![link(A, B)],
            lone_pins: vec![],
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
async fn remove_takes_only_the_connection_and_its_signatures_at_both_ends() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, id) = chain(tmp.path()).await;
    claim(&shell, &id, A, B, "ABC-123").await;
    claim(&shell, &id, B, A, "XYZ-987").await;
    shell
        .preview_connection_removal(id.clone(), link(A, B))
        .await
        .unwrap();

    shell
        .confirm_removal(id.clone(), RemovalChoice::Remove)
        .await
        .unwrap();

    let after = view(&shell).await;
    assert_eq!(after.removal, None);
    // D's pin shows what lies beyond.
    assert_eq!(shown(&after), vec![C, D, A, B, HOME]);
    let left: Vec<_> = after.connections.iter().map(|c| c.id.clone()).collect();
    assert_eq!(left, vec![link(B, C), link(B, D), link(HOME, A)]);
    assert!(after.systems.iter().all(|s| s.signatures.is_empty()));
    assert_eq!(after.unknowns, vec![], "no unknown system is left for them");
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
        .preview_connection_removal(id.clone(), link(HOME, C))
        .await
        .unwrap_err();
    assert_eq!(err.kind, ErrorKind::InvalidArgument, "no such connection");
    shell.shutdown().await;
}

#[tokio::test]
async fn the_selection_is_cleared_when_its_system_is_hidden() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, id) = chain(tmp.path()).await;
    shell.unpin_system(id.clone(), D).await.unwrap();
    shell.select_system(id.clone(), Some(C)).await.unwrap();
    shell
        .preview_connection_removal(id.clone(), link(A, B))
        .await
        .unwrap();

    shell
        .confirm_removal(id.clone(), RemovalChoice::Remove)
        .await
        .unwrap();
    assert_eq!(view(&shell).await.selected, None);

    // Bringing C back doesn't select it again.
    shell.connect(id.clone(), A, B).await.unwrap();
    assert!(shown(&view(&shell).await).contains(&C));
    assert_eq!(view(&shell).await.selected, None);
    shell.shutdown().await;
}

#[tokio::test]
async fn the_selection_stays_while_its_system_shows() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, id) = chain(tmp.path()).await;
    shell.select_system(id.clone(), Some(A)).await.unwrap();
    shell
        .preview_connection_removal(id.clone(), link(A, B))
        .await
        .unwrap();
    shell
        .confirm_removal(id.clone(), RemovalChoice::Remove)
        .await
        .unwrap();
    assert_eq!(view(&shell).await.selected, Some(A));
    shell.shutdown().await;
}

/// A pair that no home reaches: nothing asks which end to keep.
#[tokio::test]
async fn removing_a_connection_no_home_reaches_keeps_both_ends() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, id) = chain(tmp.path()).await;
    let (e, f): (u32, u32) = (31000003, 31000004);
    shell.connect(id.clone(), e, f).await.unwrap();
    for system in [e, f] {
        shell.pin_system(id.clone(), system).await.unwrap();
    }

    shell
        .preview_connection_removal(id.clone(), link(e, f))
        .await
        .unwrap();
    let preview = view(&shell).await.removal.unwrap();
    assert_eq!(preview.systems, Vec::<u32>::new());
    shell
        .confirm_removal(id.clone(), RemovalChoice::Remove)
        .await
        .unwrap();

    let after = view(&shell).await;
    assert!(shown(&after).contains(&e) && shown(&after).contains(&f));
    assert!(!after.connections.iter().any(|c| c.id == link(e, f)));
    shell.shutdown().await;
}
