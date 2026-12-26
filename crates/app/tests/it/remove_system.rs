//! Removing a system by itself (#582): offered once nothing else keeps it on
//! the map, and undone from its toast, "Removed J105443".

use std::path::Path;

use crate::common::{Recorder, offline_login};
use polarized_app::topic::{
    MapView, Notice, RemovalChoice, ScanGroup, SignatureGroup, SystemCard, UiMapId, UndoAction,
};
use polarized_app::{ErrorKind, Shell};

const HOME: u32 = 31000709;
const A: u32 = 31000007;
const A_NAME: &str = "J105443";
const B: u32 = 31000023;

/// A map with HOME as its home and A left standing alone: its connection to
/// B was removed, keeping A. A has a label and signature ABC-123.
async fn map_with_a_alone(dir: &Path) -> (Shell<Recorder>, UiMapId) {
    let shell = Shell::open(dir, Recorder::default(), offline_login())
        .await
        .unwrap();
    let id = shell.create_map("Home".into()).await.unwrap();
    shell.add_home(id.clone(), HOME).await.unwrap();
    shell.connect(id.clone(), A, B).await.unwrap();
    shell
        .set_label(id.clone(), A, Some("Old static".into()))
        .await
        .unwrap();
    shell
        .add_signature(
            id.clone(),
            A,
            "ABC-123".into(),
            ScanGroup::Signature,
            SignatureGroup::Gas,
            None,
        )
        .await
        .unwrap();
    let connection = view(&shell).await.connections[0].id.clone();
    shell
        .preview_connection_removal(id.clone(), connection, Some(A))
        .await
        .unwrap();
    shell
        .confirm_removal(id.clone(), RemovalChoice::Keep(A))
        .await
        .unwrap();
    shell.sink().clear();
    (shell, id)
}

async fn view(shell: &Shell<Recorder>) -> MapView {
    shell.get_active_map_view().await.unwrap().map.unwrap()
}

async fn card(shell: &Shell<Recorder>, id: u32) -> Option<SystemCard> {
    let systems = view(shell).await.systems;
    systems.into_iter().find(|s| s.id == id)
}

fn undoables(shell: &Shell<Recorder>) -> Vec<(u32, UndoAction)> {
    shell
        .sink()
        .all::<Notice>()
        .into_iter()
        .filter_map(|n| match n {
            Notice::Undoable { token, action, .. } => Some((token, action)),
            _ => None,
        })
        .collect()
}

#[tokio::test]
async fn a_system_left_alone_can_be_removed_and_undo_brings_it_back_as_it_was() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, id) = map_with_a_alone(tmp.path()).await;
    let before = card(&shell, A).await.expect("A stands alone");
    assert!(before.can_remove);

    shell.remove_system(id.clone(), A).await.unwrap();

    assert_eq!(card(&shell, A).await, None);
    let told = undoables(&shell);
    let [(token, action)] = told.as_slice() else {
        panic!("expected one undoable notice, got {told:?}");
    };
    let removed = UndoAction::RemovedSystem {
        system: A_NAME.into(),
    };
    assert_eq!(*action, removed);

    shell.undo(id.clone(), *token).await.unwrap();

    assert_eq!(card(&shell, A).await, Some(before));
    shell.shutdown().await;
}

#[tokio::test]
async fn removing_the_selected_system_clears_the_selection() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, id) = map_with_a_alone(tmp.path()).await;
    shell.select_system(id.clone(), Some(A)).await.unwrap();
    assert_eq!(view(&shell).await.selected, Some(A));

    shell.remove_system(id.clone(), A).await.unwrap();

    assert_eq!(view(&shell).await.selected, None);
    let (token, _) = undoables(&shell)[0].clone();
    shell.undo(id.clone(), token).await.unwrap();
    // The panel stays closed until it's opened again (#297).
    assert_eq!(view(&shell).await.selected, None);
    shell.shutdown().await;
}

#[tokio::test]
async fn a_home_a_pin_and_a_connected_system_are_refused() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, id) = map_with_a_alone(tmp.path()).await;
    let refused = async |system| {
        let error = shell.remove_system(id.clone(), system).await.unwrap_err();
        assert_eq!(error.kind, ErrorKind::InvalidArgument);
        assert!(!card(&shell, system).await.unwrap().can_remove);
    };

    refused(HOME).await;
    shell.pin_system(id.clone(), A).await.unwrap();
    refused(A).await;
    shell.unpin_system(id.clone(), A).await.unwrap();
    shell.connect(id.clone(), HOME, A).await.unwrap();
    refused(A).await;

    assert_eq!(undoables(&shell), []);
    shell.shutdown().await;
}
