//! A tidy up of the web (#688 D51): the UI keeps the picture from before it,
//! and Rust only notes that there was one, in the one undo slot.

use std::path::Path;

use crate::common::{Recorder, offline_login};
use polarized_app::topic::{MassState, Notice, UiMapId, UndoAction};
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

/// Every `Undoable` notice so far: its map, action and token.
fn undoables(shell: &Shell<Recorder>) -> Vec<(UiMapId, UndoAction, u32)> {
    let notices = shell.sink().all::<Notice>();
    let undoable = |notice: &Notice| match notice {
        Notice::Undoable {
            map_id,
            token,
            action,
            ..
        } => Some((map_id.clone(), action.clone(), *token)),
        _ => None,
    };
    notices.iter().filter_map(undoable).collect()
}

fn last_token(shell: &Shell<Recorder>) -> u32 {
    undoables(shell).last().expect("an Undoable notice").2
}

async fn is_reported(shell: &Shell<Recorder>) -> bool {
    let view = shell.get_active_map_view().await.unwrap().map.unwrap();
    view.connections[0].reported.mass.is_some()
}

#[tokio::test]
async fn a_tidy_up_takes_the_undo_slot() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, map, connection) = with_connection(tmp.path()).await;
    shell
        .report_mass(map.clone(), connection, MassState::Critical)
        .await
        .unwrap();
    let older = last_token(&shell);

    shell.tidied_up(map.clone()).unwrap();
    let (of, action, token) = undoables(&shell).pop().unwrap();
    assert_eq!((of, action), (map.clone(), UndoAction::TidiedUp));

    let refused = shell.undo(map.clone(), older).await.unwrap_err();
    assert_eq!(refused.kind, ErrorKind::InvalidArgument);
    shell.undo(map.clone(), token).await.unwrap();
    assert!(is_reported(&shell).await, "it changes nothing on the map");
    // It works once.
    shell.undo(map, token).await.unwrap_err();
    shell.shutdown().await;
}

#[tokio::test]
async fn a_newer_action_takes_the_undo_slot_from_a_tidy_up() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, map, connection) = with_connection(tmp.path()).await;
    shell.tidied_up(map.clone()).unwrap();
    let tidy_up = last_token(&shell);

    shell
        .report_mass(map.clone(), connection, MassState::Critical)
        .await
        .unwrap();
    let refused = shell.undo(map.clone(), tidy_up).await.unwrap_err();
    assert_eq!(refused.kind, ErrorKind::InvalidArgument);
    // Its toast closes as the newer one opens, which leaves the newer undo.
    shell.forget_undo(map.clone(), tidy_up).await.unwrap();
    shell.undo(map, last_token(&shell)).await.unwrap();
    assert!(!is_reported(&shell).await);
    shell.shutdown().await;
}

#[tokio::test]
async fn a_tidy_up_of_a_map_that_no_longer_shows_offers_no_undo() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, map, _) = with_connection(tmp.path()).await;
    shell.create_map("Other".into()).await.unwrap();

    shell.tidied_up(map).unwrap();
    assert_eq!(undoables(&shell), []);
    shell.shutdown().await;
}
