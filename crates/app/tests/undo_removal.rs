//! The undo toast's one slot (#91, #84 §7, #323): a cascade removal's
//! "undoable" notice with its undo token, `undo(map_id, token)`, and when
//! the token stops working.

use std::any::Any;
use std::path::Path;
use std::sync::{Arc, Mutex};

use polarized_app::topic::{
    MapView, Notice, PasteScope, RemovalChoice, ScanGroup, SignatureGroup, UiMapId, UndoAction,
};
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

/// A map with HOME as its home and the connections `links`.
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

/// A map with HOME - A - B - C.
async fn chain(dir: &Path) -> (Shell<Recorder>, UiMapId) {
    map(dir, &[(HOME, A), (A, B), (B, C)]).await
}

async fn add_signature(shell: &Shell<Recorder>, id: &UiMapId, system: u32, sig: &str) {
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

/// The undo token of the last notice, which must be an `Undoable`.
fn last_token(shell: &Shell<Recorder>) -> u32 {
    match shell.sink().all::<Notice>().last() {
        Some(Notice::Undoable { token, .. }) => *token,
        other => panic!("expected an Undoable notice, got {other:?}"),
    }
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
    shell
        .confirm_removal(id.clone(), RemovalChoice::Remove)
        .await
        .unwrap();
    last_token(shell)
}

#[tokio::test]
async fn confirming_a_removal_sends_a_removed_notice_with_an_undo_token() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, id) = chain(tmp.path()).await;

    remove(&shell, &id, A, B).await;

    let notices = shell.sink().all::<Notice>();
    let Some(Notice::Undoable { map_id, action, .. }) = notices.last() else {
        panic!("no Undoable notice in {notices:?}");
    };
    assert_eq!(map_id, &id);
    assert_eq!(
        action,
        &UndoAction::Removed {
            systems: 2,
            connections: 2
        }
    );
    shell.shutdown().await;
}

#[tokio::test]
async fn undo_brings_back_everything_the_removal_took() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, id) = chain(tmp.path()).await;
    let before = view(&shell).await;
    let token = remove(&shell, &id, A, B).await;
    assert_eq!(shown(&view(&shell).await), [A, HOME]);

    shell.undo(id.clone(), token).await.unwrap();

    assert_eq!(view(&shell).await, before);
    // A token works once.
    let again = shell.undo(id.clone(), token).await.unwrap_err();
    assert_eq!(again.kind, ErrorKind::InvalidArgument);
    shell.shutdown().await;
}

#[tokio::test]
async fn the_x_on_a_claimed_signature_gets_the_toast_and_undo_writes_the_signature_back() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, id) = chain(tmp.path()).await;
    claim(&shell, &id, A, B, "ABC-123").await;
    let before = view(&shell).await;

    shell
        .remove_signature(id.clone(), A, "ABC-123".into())
        .await
        .unwrap();
    shell
        .confirm_removal(id.clone(), RemovalChoice::Remove)
        .await
        .unwrap();
    let token = last_token(&shell);
    assert_eq!(shown(&view(&shell).await), [A, HOME]);

    shell.undo(id.clone(), token).await.unwrap();

    // The signature is back and leads to B again, with no other work.
    assert_eq!(view(&shell).await, before);
    shell.shutdown().await;
}

/// HOME - A, HOME - B, A - B, A - C. In A, AAA-111 leads to B (which HOME
/// reaches another way), BBB-222 to C (a dead end); CCC-333 is unclaimed.
async fn pasted(dir: &Path) -> (Shell<Recorder>, UiMapId, Vec<String>) {
    let (shell, id) = map(dir, &[(HOME, A), (HOME, B), (A, B), (A, C)]).await;
    claim(&shell, &id, A, B, "AAA-111").await;
    claim(&shell, &id, A, C, "BBB-222").await;
    add_signature(&shell, &id, A, "CCC-333").await;
    let missing = ["AAA-111", "BBB-222", "CCC-333"].map(String::from).to_vec();
    (shell, id, missing)
}

#[tokio::test]
async fn a_pastes_remove_gets_the_toast_and_undo_brings_back_all_it_took() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, id, missing) = pasted(tmp.path()).await;
    let before = view(&shell).await;

    shell
        .remove_signatures(id.clone(), A, missing)
        .await
        .unwrap();
    shell
        .confirm_removal(id.clone(), RemovalChoice::Remove)
        .await
        .unwrap();
    let token = last_token(&shell);
    assert!(!shown(&view(&shell).await).contains(&C));

    shell.undo(id.clone(), token).await.unwrap();

    assert_eq!(view(&shell).await, before);
    shell.shutdown().await;
}

#[tokio::test]
async fn a_pastes_remove_only_those_that_take_no_systems_gets_the_toast_too() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, id, missing) = pasted(tmp.path()).await;
    let before = view(&shell).await;

    shell
        .preview_missing_removal(id.clone(), A, missing, PasteScope::OnlySparing)
        .await
        .unwrap();
    shell
        .confirm_removal(id.clone(), RemovalChoice::Paste(PasteScope::OnlySparing))
        .await
        .unwrap();
    let notices = shell.sink().all::<Notice>();
    let Some(Notice::Undoable { token, action, .. }) = notices.last().cloned() else {
        panic!("no Undoable notice in {notices:?}");
    };
    assert_eq!(
        action,
        UndoAction::Removed {
            systems: 0,
            connections: 1
        }
    );

    shell.undo(id.clone(), token).await.unwrap();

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

    let refused = shell.undo(id.clone(), older).await.unwrap_err();
    assert_eq!(refused.kind, ErrorKind::InvalidArgument);
    assert_eq!(shown(&view(&shell).await), [A, HOME]);

    shell.undo(id.clone(), newer).await.unwrap();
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

    let refused = shell.undo(id.clone(), token).await.unwrap_err();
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

    let refused = shell.undo(id.clone(), token).await.unwrap_err();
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

    shell.undo(id.clone(), token).await.unwrap();
    // Ordered by ID, as in the view.
    assert_eq!(shown(&view(&shell).await), [C, A, B, HOME]);
    shell.shutdown().await;
}

#[tokio::test]
async fn only_those_taking_no_systems_that_only_deletes_gets_the_deleted_signatures_undo() {
    let tmp = tempfile::tempdir().unwrap();
    // In A, BBB-222 leads to C (a dead end); CCC-333 is unclaimed, so
    // removing only the missing signatures that take no systems marks
    // nothing and only deletes CCC-333.
    let (shell, id) = map(tmp.path(), &[(HOME, A), (A, C), (HOME, B)]).await;
    claim(&shell, &id, A, C, "BBB-222").await;
    add_signature(&shell, &id, A, "CCC-333").await;
    let older = remove(&shell, &id, HOME, B).await;
    let before = view(&shell).await;
    let missing = ["BBB-222", "CCC-333"].map(String::from).to_vec();

    shell
        .remove_signatures(id.clone(), A, missing)
        .await
        .unwrap();
    shell
        .confirm_removal(id.clone(), RemovalChoice::Paste(PasteScope::OnlySparing))
        .await
        .unwrap();
    let (token, action) = last_undoable(&shell);
    assert_ne!(token, older, "a newer toast");
    assert_eq!(
        action,
        UndoAction::DeletedSignatures {
            sig_ids: vec!["CCC-333".into()]
        }
    );

    shell.undo(id.clone(), token).await.unwrap();
    assert_eq!(view(&shell).await, before);
    let refused = shell.undo(id.clone(), older).await.unwrap_err();
    assert_eq!(
        refused.kind,
        ErrorKind::InvalidArgument,
        "the older record is replaced"
    );
    shell.shutdown().await;
}

#[tokio::test]
async fn an_ordinary_edit_keeps_the_undo_record() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, id) = chain(tmp.path()).await;
    let token = remove(&shell, &id, A, B).await;

    add_signature(&shell, &id, HOME, "XYZ-789").await;

    shell.undo(id.clone(), token).await.unwrap();
    assert_eq!(shown(&view(&shell).await), [C, A, B, HOME]);
    shell.shutdown().await;
}

#[tokio::test]
async fn a_token_works_only_with_the_map_it_was_given_for() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, id) = chain(tmp.path()).await;
    let other = shell.create_map("Other".into()).await.unwrap();
    shell.set_active_map(id.clone()).await.unwrap();
    let token = remove(&shell, &id, A, B).await;

    let refused = shell.undo(other, token).await.unwrap_err();
    assert_eq!(refused.kind, ErrorKind::InvalidArgument);

    shell.undo(id.clone(), token).await.unwrap();
    assert_eq!(shown(&view(&shell).await), [C, A, B, HOME]);
    shell.shutdown().await;
}

#[tokio::test]
async fn closing_the_toast_stops_its_token_working() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, id) = chain(tmp.path()).await;
    let token = remove(&shell, &id, A, B).await;

    shell.forget_undo(id.clone(), token).await.unwrap();

    let refused = shell.undo(id.clone(), token).await.unwrap_err();
    assert_eq!(refused.kind, ErrorKind::InvalidArgument);
    assert_eq!(shown(&view(&shell).await), [A, HOME]);
    shell.shutdown().await;
}

#[tokio::test]
async fn closing_an_older_toast_keeps_the_newer_record() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, id) = chain(tmp.path()).await;
    let older = remove(&shell, &id, B, C).await;
    let newer = remove(&shell, &id, A, B).await;

    shell.forget_undo(id.clone(), older).await.unwrap();

    shell.undo(id.clone(), newer).await.unwrap();
    assert_eq!(shown(&view(&shell).await), [A, B, HOME]);
    shell.shutdown().await;
}

/// The last notice, which must be an `Undoable`: its token and wording.
fn last_undoable(shell: &Shell<Recorder>) -> (u32, UndoAction) {
    match shell.sink().all::<Notice>().last() {
        Some(Notice::Undoable { token, action, .. }) => (*token, action.clone()),
        other => panic!("expected an Undoable notice, got {other:?}"),
    }
}

#[tokio::test]
async fn the_x_on_an_unclaimed_signature_deletes_it_with_an_undo() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, id) = chain(tmp.path()).await;
    add_signature(&shell, &id, A, "ABC-123").await;
    let before = view(&shell).await;

    shell
        .remove_signature(id.clone(), A, "ABC-123".into())
        .await
        .unwrap();
    let (token, action) = last_undoable(&shell);
    assert_eq!(
        action,
        UndoAction::DeletedSignatures {
            sig_ids: vec!["ABC-123".into()]
        }
    );
    assert_ne!(view(&shell).await, before, "deleted at once");

    shell.undo(id.clone(), token).await.unwrap();

    assert_eq!(view(&shell).await, before);
    shell.shutdown().await;
}

#[tokio::test]
async fn a_pastes_remove_with_nothing_claimed_deletes_them_with_one_undo() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, id) = chain(tmp.path()).await;
    for sig in ["AAA-111", "BBB-222", "CCC-333"] {
        add_signature(&shell, &id, A, sig).await;
    }
    let before = view(&shell).await;

    shell
        .remove_signatures(
            id.clone(),
            A,
            ["AAA-111", "CCC-333", "ZZZ-999"].map(String::from).to_vec(),
        )
        .await
        .unwrap();
    let (token, action) = last_undoable(&shell);
    assert_eq!(
        action,
        UndoAction::DeletedSignatures {
            sig_ids: vec!["AAA-111".into(), "CCC-333".into()]
        },
        "only those the system had"
    );

    shell.undo(id.clone(), token).await.unwrap();

    assert_eq!(view(&shell).await, before);
    shell.shutdown().await;
}

#[tokio::test]
async fn undoing_a_delete_leaves_a_signature_added_again_since() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, id) = chain(tmp.path()).await;
    add_signature(&shell, &id, A, "ABC-123").await;
    shell
        .remove_signature(id.clone(), A, "ABC-123".into())
        .await
        .unwrap();
    let (token, _) = last_undoable(&shell);
    shell
        .set_signature(
            id.clone(),
            A,
            "ABC-123".into(),
            ScanGroup::Signature,
            SignatureGroup::Relic,
            None,
        )
        .await
        .unwrap();
    let again = view(&shell).await;

    shell.undo(id.clone(), token).await.unwrap();

    assert_eq!(view(&shell).await, again, "the newer one stays as it is");
    shell.shutdown().await;
}

#[tokio::test]
async fn deleting_a_signature_replaces_an_older_removals_record() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, id) = chain(tmp.path()).await;
    add_signature(&shell, &id, HOME, "ABC-123").await;
    let older = remove(&shell, &id, B, C).await;

    shell
        .remove_signature(id.clone(), HOME, "ABC-123".into())
        .await
        .unwrap();

    let refused = shell.undo(id.clone(), older).await.unwrap_err();
    assert_eq!(refused.kind, ErrorKind::InvalidArgument);
    shell.shutdown().await;
}

#[tokio::test]
async fn deleting_a_signature_that_isnt_there_gets_no_toast() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, id) = chain(tmp.path()).await;
    let token = remove(&shell, &id, B, C).await;

    shell
        .remove_signature(id.clone(), A, "ABC-123".into())
        .await
        .unwrap();

    assert_eq!(last_token(&shell), token, "no new toast");
    shell.shutdown().await;
}
