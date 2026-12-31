//! The Remove in a paste's offer to remove missing signatures (#92, #752,
//! #754): one removal of them all at once, each claimed one with its
//! connection.

use std::path::Path;

use crate::common::{Recorder, offline_login};
use polarized_app::Shell;
use polarized_app::topic::{MapView, Notice, ScanGroup, SignatureGroup, UiMapId, UndoAction};

const HOME: u32 = 31000709;
const A: u32 = 31000007;
const B: u32 = 31000023;
const C: u32 = 31000001;

/// A map with the given connections, HOME its home.
async fn map(dir: &Path, links: &[(u32, u32)]) -> (Shell<Recorder>, UiMapId) {
    let shell = Shell::open(dir, Recorder::default(), offline_login())
        .await
        .unwrap();
    let id = shell.create_map("Home".into()).await.unwrap();
    shell.add_home(id.clone(), HOME).await.unwrap();
    for &(a, b) in links {
        shell.connect(id.clone(), a, b).await.unwrap();
    }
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

fn signatures(view: &MapView, system: u32) -> Vec<String> {
    view.systems
        .iter()
        .find(|s| s.id == system)
        .map(|s| s.signatures.iter().map(|l| l.sig_id.clone()).collect())
        .unwrap_or_default()
}

fn ids(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| s.to_string()).collect()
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
async fn the_toast_counts_the_connections_and_the_systems_they_hid() {
    let tmp = tempfile::tempdir().unwrap();
    // A's AAA-111 leads to B and BBB-222 to C, with B - C. CCC-333 is
    // unclaimed.
    let (shell, id) = map(tmp.path(), &[(HOME, A), (A, B), (A, C), (B, C)]).await;
    claim(&shell, &id, A, B, "AAA-111").await;
    claim(&shell, &id, A, C, "BBB-222").await;
    add_signature(&shell, &id, A, "CCC-333").await;

    shell
        .remove_signatures(id.clone(), A, ids(&["AAA-111", "BBB-222", "CCC-333"]))
        .await
        .unwrap();

    assert_eq!(shown(&view(&shell).await), [A, HOME]);
    assert_eq!(
        told(&shell),
        [(UndoAction::Removed { connections: 2 }, 2)],
        "Removed 2 connections. 2 systems are now hidden."
    );
    shell.shutdown().await;
}

#[tokio::test]
async fn remove_takes_their_connections_and_every_missing_signature() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, id) = map(tmp.path(), &[(HOME, A), (A, B), (B, C)]).await;
    claim(&shell, &id, A, B, "AAA-111").await;
    claim(&shell, &id, B, A, "XYZ-987").await;
    add_signature(&shell, &id, A, "CCC-333").await;
    add_signature(&shell, &id, A, "DDD-444").await;
    shell.pin_system(id.clone(), C).await.unwrap();

    shell
        .remove_signatures(id.clone(), A, ids(&["AAA-111", "CCC-333"]))
        .await
        .unwrap();
    let after = view(&shell).await;
    assert_eq!(shown(&after), vec![C, A, B, HOME], "C's pin shows B");
    let left: Vec<_> = after.connections.iter().map(|c| c.id.clone()).collect();
    assert_eq!(left, vec![link(B, C), link(HOME, A)]);
    assert_eq!(signatures(&after, A), ids(&["DDD-444"]));
    assert!(signatures(&after, B).is_empty());
    shell.shutdown().await;
}

#[tokio::test]
async fn with_no_missing_signature_claimed_only_they_go() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, id) = map(tmp.path(), &[(HOME, A)]).await;
    add_signature(&shell, &id, A, "CCC-333").await;

    shell
        .remove_signatures(id.clone(), A, ids(&["CCC-333"]))
        .await
        .unwrap();

    let after = view(&shell).await;
    assert!(signatures(&after, A).is_empty());
    shell.shutdown().await;
}
