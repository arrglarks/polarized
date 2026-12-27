//! Seen in game reports with an undo (#336, spec #316 §3.1): Mass reduced,
//! Mass critical and Collapsed, on a connection or a signature's wormhole,
//! send an undoable notice, and Undo puts back what was there before.

use std::path::Path;

use crate::common::{Recorder, offline_login};
use polarized_app::topic::{
    ConnectionLine, MapView, MassState, Notice, ScanGroup, SignatureGroup, UiMapId, UndoAction,
    UnknownSystem,
};
use polarized_app::{ErrorKind, Shell};

const J123555: u32 = 31000709;
const J105443: u32 = 31000007;

/// A map with J123555 as its home, connected to J105443.
async fn with_connection(dir: &Path) -> (Shell<Recorder>, UiMapId, String) {
    let shell = Shell::open(dir, Recorder::default(), offline_login())
        .await
        .unwrap();
    let id = shell.create_map("Home".into()).await.unwrap();
    shell.add_home(id.clone(), J123555).await.unwrap();
    shell.connect(id.clone(), J123555, J105443).await.unwrap();
    (shell, id, format!("{J105443}:{J123555}"))
}

/// A map with J123555 as its home and an unclaimed wormhole signature
/// ABC-123 in it.
async fn with_unknown(dir: &Path) -> (Shell<Recorder>, UiMapId) {
    let shell = Shell::open(dir, Recorder::default(), offline_login())
        .await
        .unwrap();
    let id = shell.create_map("Home".into()).await.unwrap();
    shell.add_home(id.clone(), J123555).await.unwrap();
    shell
        .add_signature(
            id.clone(),
            J123555,
            "ABC-123".into(),
            ScanGroup::Signature,
            SignatureGroup::Wormhole,
            None,
        )
        .await
        .unwrap();
    (shell, id)
}

async fn view(shell: &Shell<Recorder>) -> MapView {
    shell.get_active_map_view().await.unwrap().map.unwrap()
}

async fn line(shell: &Shell<Recorder>) -> ConnectionLine {
    view(shell).await.connections.into_iter().next().unwrap()
}

async fn unknown(shell: &Shell<Recorder>) -> UnknownSystem {
    view(shell).await.unknowns.into_iter().next().unwrap()
}

/// The last notice, which must be an `Undoable`: its action and token.
fn last_undoable(shell: &Shell<Recorder>) -> (UndoAction, u32) {
    match shell.sink().all::<Notice>().last() {
        Some(Notice::Undoable { action, token, .. }) => (action.clone(), *token),
        other => panic!("expected an Undoable notice, got {other:?}"),
    }
}

fn undoables(shell: &Shell<Recorder>) -> usize {
    shell
        .sink()
        .all::<Notice>()
        .iter()
        .filter(|n| matches!(n, Notice::Undoable { .. }))
        .count()
}

#[tokio::test]
async fn reporting_mass_on_a_connection_offers_an_undo_that_clears_it() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, map, conn) = with_connection(tmp.path()).await;

    shell
        .report_mass(map.clone(), conn.clone(), MassState::Critical)
        .await
        .unwrap();

    let (action, token) = last_undoable(&shell);
    assert_eq!(
        action,
        UndoAction::ReportedMass {
            reported_on: "J105443 → J123555".into(),
            mass: MassState::Critical,
        }
    );
    shell.undo(map.clone(), token).await.unwrap();
    assert_eq!(line(&shell).await.reported.mass, None);
    shell.shutdown().await;
}

#[tokio::test]
async fn undoing_a_mass_report_puts_back_the_older_one_it_replaced() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, map, conn) = with_connection(tmp.path()).await;
    shell
        .report_mass(map.clone(), conn.clone(), MassState::Reduced)
        .await
        .unwrap();
    let older = line(&shell).await.reported.mass.unwrap();

    shell
        .report_mass(map.clone(), conn.clone(), MassState::Critical)
        .await
        .unwrap();
    let (_, token) = last_undoable(&shell);
    shell.undo(map.clone(), token).await.unwrap();

    assert_eq!(line(&shell).await.reported.mass, Some(older));
    shell.shutdown().await;
}

#[tokio::test]
async fn undoing_collapsed_brings_back_size_and_seen_in_game() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, map, conn) = with_connection(tmp.path()).await;
    shell
        .set_hole_type(map.clone(), conn.clone(), J123555, Some("H296".into()))
        .await
        .unwrap();
    let before = line(&shell).await;
    assert!(before.size.is_some());

    shell
        .mark_collapsed(map.clone(), conn.clone())
        .await
        .unwrap();
    let (action, token) = last_undoable(&shell);
    assert_eq!(
        action,
        UndoAction::MarkedCollapsed {
            connection: "J105443 → J123555".into()
        }
    );
    assert_eq!(line(&shell).await.size, None);
    shell.undo(map.clone(), token).await.unwrap();

    let after = line(&shell).await;
    assert!(!after.collapsed);
    assert_eq!(after.reported.collapsed, None);
    assert_eq!(after.size, before.size);
    assert_eq!(after.estimate, before.estimate);
    shell.shutdown().await;
}

#[tokio::test]
async fn marking_a_collapsed_connection_collapsed_again_offers_no_new_undo() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, map, conn) = with_connection(tmp.path()).await;
    shell
        .mark_collapsed(map.clone(), conn.clone())
        .await
        .unwrap();
    let (_, token) = last_undoable(&shell);

    shell
        .mark_collapsed(map.clone(), conn.clone())
        .await
        .unwrap();

    assert_eq!(undoables(&shell), 1);
    shell.undo(map.clone(), token).await.unwrap();
    assert!(!line(&shell).await.collapsed);
    shell.shutdown().await;
}

#[tokio::test]
async fn reporting_mass_on_a_signatures_wormhole_offers_an_undo() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, map) = with_unknown(tmp.path()).await;
    shell
        .report_signature_mass(map.clone(), J123555, "ABC-123".into(), MassState::Reduced)
        .await
        .unwrap();
    let older = unknown(&shell).await.reported.mass.unwrap();

    shell
        .report_signature_mass(map.clone(), J123555, "ABC-123".into(), MassState::Critical)
        .await
        .unwrap();
    let (action, token) = last_undoable(&shell);
    assert_eq!(
        action,
        UndoAction::ReportedMass {
            reported_on: "ABC-123".into(),
            mass: MassState::Critical,
        }
    );
    shell.undo(map.clone(), token).await.unwrap();

    assert_eq!(unknown(&shell).await.reported.mass, Some(older));
    shell.shutdown().await;
}

#[tokio::test]
async fn clearing_a_mass_report_offers_no_undo_and_the_reports_own_brings_nothing_back() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, map, conn) = with_connection(tmp.path()).await;
    shell
        .report_mass(map.clone(), conn.clone(), MassState::Reduced)
        .await
        .unwrap();
    shell
        .report_mass(map.clone(), conn.clone(), MassState::Critical)
        .await
        .unwrap();
    let (_, token) = last_undoable(&shell);

    shell.clear_mass(map.clone(), conn.clone()).await.unwrap();

    assert_eq!(
        undoables(&shell),
        2,
        "one for each report, none for the clear"
    );
    shell.undo(map.clone(), token).await.unwrap();
    assert_eq!(line(&shell).await.reported.mass, None);
    shell.shutdown().await;

    let tmp = tempfile::tempdir().unwrap();
    let (shell, map) = with_unknown(tmp.path()).await;
    shell
        .report_signature_mass(map.clone(), J123555, "ABC-123".into(), MassState::Reduced)
        .await
        .unwrap();
    let (_, token) = last_undoable(&shell);

    shell
        .clear_signature_mass(map.clone(), J123555, "ABC-123".into())
        .await
        .unwrap();

    assert_eq!(
        undoables(&shell),
        1,
        "one for the report, none for the clear"
    );
    shell.undo(map.clone(), token).await.unwrap();
    assert_eq!(unknown(&shell).await.reported.mass, None);
    shell.shutdown().await;
}

#[tokio::test]
async fn a_report_then_a_newer_report_refuses_the_older_token() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, map, conn) = with_connection(tmp.path()).await;
    shell
        .report_mass(map.clone(), conn.clone(), MassState::Reduced)
        .await
        .unwrap();
    let (_, older) = last_undoable(&shell);

    shell
        .mark_collapsed(map.clone(), conn.clone())
        .await
        .unwrap();

    let e = shell.undo(map.clone(), older).await.unwrap_err();
    assert_eq!(e.kind, ErrorKind::InvalidArgument);
    shell.shutdown().await;
}
