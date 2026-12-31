//! Remove in the Connection panel (#89, #752, #754): it takes only that
//! connection, at once, and its toast says how many systems it hid.

use std::path::Path;

use crate::common::{Recorder, offline_login};
use polarized_app::topic::{
    ConnectionPick, LeadsTo, MapView, Notice, ScanGroup, SignatureGroup, UiMapId, UndoAction,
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

async fn add_signature(shell: &Shell<Recorder>, id: &UiMapId, system: u32, sig: &str) {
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
}

/// Claims `sig` in `system` for `system`'s wormhole of connection
/// `system`-`other`.
async fn claim(shell: &Shell<Recorder>, id: &UiMapId, system: u32, other: u32, sig: &str) {
    add_signature(shell, id, system, sig).await;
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

/// What each undo toast said, in order: its action, and how many systems it
/// hid.
fn told(shell: &Shell<Recorder>) -> Vec<(UndoAction, u32)> {
    let toasts = shell.sink().all::<Notice>().into_iter();
    toasts
        .filter_map(|notice| match notice {
            Notice::Undoable { action, hidden, .. } => Some((action, hidden)),
            _ => None,
        })
        .collect()
}

#[tokio::test]
async fn remove_takes_only_the_connection_and_its_signatures_at_both_ends() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, id) = chain(tmp.path()).await;
    claim(&shell, &id, A, B, "ABC-123").await;
    claim(&shell, &id, B, A, "XYZ-987").await;
    shell
        .remove_connection(id.clone(), link(A, B))
        .await
        .unwrap();

    let after = view(&shell).await;
    // D's pin shows what lies beyond.
    assert_eq!(shown(&after), vec![C, D, A, B, HOME]);
    let left: Vec<_> = after.connections.iter().map(|c| c.id.clone()).collect();
    assert_eq!(left, vec![link(B, C), link(B, D), link(HOME, A)]);
    assert!(after.systems.iter().all(|s| s.signatures.is_empty()));
    assert_eq!(after.unknowns, vec![], "no unknown system is left for them");
    shell.shutdown().await;
}

#[tokio::test]
async fn a_connection_the_map_does_not_have_is_refused() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, id) = chain(tmp.path()).await;
    let err = shell
        .remove_connection(id.clone(), link(HOME, C))
        .await
        .unwrap_err();
    assert_eq!(err.kind, ErrorKind::InvalidArgument);
    assert_eq!(told(&shell), []);
    shell.shutdown().await;
}

#[tokio::test]
async fn the_toast_counts_the_systems_it_hid() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, id) = chain(tmp.path()).await;
    let removed = |hidden| (UndoAction::Removed { connections: 1 }, hidden);

    // D's pin still shows what lies beyond.
    shell
        .remove_connection(id.clone(), link(A, B))
        .await
        .unwrap();
    assert_eq!(told(&shell), [removed(0)]);

    shell.connect(id.clone(), A, B).await.unwrap();
    shell.unpin_system(id.clone(), D).await.unwrap();
    shell
        .remove_connection(id.clone(), link(A, B))
        .await
        .unwrap();
    assert_eq!(told(&shell).last(), Some(&removed(3)), "B, C and D");
    shell.shutdown().await;
}

#[tokio::test]
async fn the_selection_is_cleared_when_its_system_is_hidden() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, id) = chain(tmp.path()).await;
    shell.unpin_system(id.clone(), D).await.unwrap();
    shell.select_system(id.clone(), Some(C)).await.unwrap();
    shell
        .remove_connection(id.clone(), link(A, B))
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
        .remove_connection(id.clone(), link(A, B))
        .await
        .unwrap();
    assert_eq!(view(&shell).await.selected, Some(A));
    shell.shutdown().await;
}

/// A jump's connection and one founded on a signature, recorded for the same
/// hole, are one connection to a member (ADR 0010).
#[tokio::test]
async fn a_hole_recorded_as_two_entries_goes_as_one_connection() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, id) = chain(tmp.path()).await;
    add_signature(&shell, &id, B, "ABC-123").await;
    let named = shell.lead_to(id.clone(), B, "ABC-123".into(), C, ConnectionPick::New);
    assert_eq!(named.await.unwrap(), LeadsTo::Done);
    let founded = format!("{}@{B}/ABC-123", link(B, C));
    let lines = view(&shell).await.connections;
    assert!(lines.iter().any(|c| c.id == founded));
    assert!(!lines.iter().any(|c| c.id == link(B, C)), "shown as one");

    shell.remove_connection(id.clone(), founded).await.unwrap();

    let after = view(&shell).await;
    assert!(!shown(&after).contains(&C));
    assert_eq!(
        told(&shell),
        [(UndoAction::Removed { connections: 1 }, 1)],
        "Removed the connection. 1 system is now hidden."
    );
    shell.shutdown().await;
}

/// A pair that no home reaches.
#[tokio::test]
async fn removing_a_connection_no_home_reaches_keeps_both_pinned_ends() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, id) = chain(tmp.path()).await;
    let (e, f): (u32, u32) = (31000003, 31000004);
    shell.connect(id.clone(), e, f).await.unwrap();
    for system in [e, f] {
        shell.pin_system(id.clone(), system).await.unwrap();
    }

    shell
        .remove_connection(id.clone(), link(e, f))
        .await
        .unwrap();

    let after = view(&shell).await;
    assert!(shown(&after).contains(&e) && shown(&after).contains(&f));
    assert!(!after.connections.iter().any(|c| c.id == link(e, f)));
    shell.shutdown().await;
}
