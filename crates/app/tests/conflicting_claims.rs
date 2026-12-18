//! Conflicting claims (spec #100 §9): when members' merged edits claim one
//! wormhole signature for more than one connection, every member sees the
//! conflict on its row, on each claimant's line and in each claimant's
//! Connection panel, until someone keeps one claim or none.
//!
//! A single member can't claim a claimed sig, so these tests make the
//! second claim with the `force_wormhole` test fixture, as a merge would.

use std::any::Any;
use std::path::Path;
use std::sync::{Arc, Mutex};

use polarized_app::topic::{
    ConnectionLine, ConnectionPick, LeadsTo, MapView, Notice, RemovalChoice, RemovalTrigger,
    RepointPreview, ScanGroup, SignatureGroup, SignatureLine, UiMapId, UndoAction,
};
use polarized_app::{ErrorKind, Login, Shell, Sink, UiEvent};
use polarized_esi::fake::{MemoryKeychain, NoBrowser};
use polarized_esi::{EsiConfig, SsoConfig};

const HOME: u32 = 31000709;
const A: u32 = 31000007;
const B: u32 = 31000023;
const C: u32 = 31000001;
const X: u32 = 31000010;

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

/// HOME - A, A's wormhole signature ABC-123 named as leading to B (founding
/// it), B - C beyond, and A - X also claiming ABC-123.
async fn conflict(dir: &Path) -> (Shell<Recorder>, UiMapId) {
    let shell = Shell::open(dir, Recorder::default(), offline_login())
        .await
        .unwrap();
    let id = shell.create_map("Home".into()).await.unwrap();
    shell.add_home(id.clone(), HOME).await.unwrap();
    shell.connect(id.clone(), HOME, A).await.unwrap();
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
    let named = shell
        .lead_to(id.clone(), A, "ABC-123".into(), B, ConnectionPick::Decide)
        .await
        .unwrap();
    assert_eq!(named, LeadsTo::Done);
    shell.connect(id.clone(), B, C).await.unwrap();
    shell.connect(id.clone(), A, X).await.unwrap();
    shell
        .force_wormhole(id.clone(), bare(X), A, Some("ABC-123".into()), None)
        .await
        .unwrap();
    (shell, id)
}

fn founded() -> String {
    format!("{}:{}@{A}/ABC-123", A.min(B), A.max(B))
}

fn bare(to: u32) -> String {
    format!("{}:{}", A.min(to), A.max(to))
}

async fn view(shell: &Shell<Recorder>) -> MapView {
    shell.get_active_map_view().await.unwrap().map.unwrap()
}

fn row(view: &MapView) -> &SignatureLine {
    &view.systems.iter().find(|s| s.id == A).unwrap().signatures[0]
}

fn line<'a>(view: &'a MapView, id: &str) -> &'a ConnectionLine {
    view.connections.iter().find(|c| c.id == id).unwrap()
}

fn shown(view: &MapView) -> Vec<u32> {
    let mut ids: Vec<u32> = view.systems.iter().map(|s| s.id).collect();
    ids.sort();
    ids
}

fn undo_actions(shell: &Shell<Recorder>) -> Vec<UndoAction> {
    shell
        .sink()
        .all::<Notice>()
        .into_iter()
        .filter_map(|n| match n {
            Notice::Undoable { action, .. } => Some(action),
            _ => None,
        })
        .collect()
}

fn removed_notices(shell: &Shell<Recorder>) -> Vec<u32> {
    shell
        .sink()
        .all::<Notice>()
        .into_iter()
        .filter_map(|n| match n {
            Notice::Undoable { token, .. } => Some(token),
            _ => None,
        })
        .collect()
}

async fn resolve(shell: &Shell<Recorder>, id: &UiMapId, keep: Option<String>) {
    shell
        .resolve_conflict(id.clone(), A, "ABC-123".into(), keep)
        .await
        .unwrap();
}

#[tokio::test]
async fn the_row_names_every_claimant_and_each_claimant_marks_its_side() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, _) = conflict(tmp.path()).await;

    let v = view(&shell).await;
    let claimants: Vec<(&str, u32)> = row(&v)
        .conflict
        .iter()
        .map(|c| (c.connection_id.as_str(), c.system.id))
        .collect();
    // In connection ID order: A:X sorts before A:B (X < B).
    assert_eq!(claimants, [(bare(X).as_str(), X), (founded().as_str(), B)]);
    for id in [founded(), bare(X)] {
        let l = line(&v, &id);
        let (in_a, far) = if l.a == A {
            (&l.a_wormhole, &l.b_wormhole)
        } else {
            (&l.b_wormhole, &l.a_wormhole)
        };
        assert!(in_a.conflict, "{id}: the side holding ABC-123");
        assert!(!far.conflict, "{id}: the far side");
    }
    assert!(!line(&v, &bare(HOME)).a_wormhole.conflict);
    shell.shutdown().await;
}

#[tokio::test]
async fn a_collapsed_claimant_still_counts() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, id) = conflict(tmp.path()).await;

    shell.mark_collapsed(id.clone(), bare(X)).await.unwrap();

    assert_eq!(row(&view(&shell).await).conflict.len(), 2);
    shell.shutdown().await;
}

#[tokio::test]
async fn keeping_the_founding_claim_un_claims_the_other_at_once_with_an_undo() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, id) = conflict(tmp.path()).await;

    resolve(&shell, &id, Some(founded())).await;

    let v = view(&shell).await;
    assert!(v.removal.is_none(), "no preview");
    assert!(row(&v).conflict.is_empty());
    assert_eq!(row(&v).far_end.as_ref().unwrap().system.id, B);
    let l = line(&v, &bare(X));
    assert_eq!(
        (l.a_wormhole.sig_id.clone(), l.b_wormhole.sig_id.clone()),
        (None, None)
    );
    assert_eq!(
        undo_actions(&shell),
        [UndoAction::Kept {
            sig_id: "ABC-123".into(),
            to: "J222914".into()
        }],
        "Kept ABC-123 as the hole to J222914"
    );
    shell.shutdown().await;
}

#[tokio::test]
async fn undoing_a_keep_brings_the_conflict_back() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, id) = conflict(tmp.path()).await;
    resolve(&shell, &id, Some(founded())).await;

    let token = *removed_notices(&shell).last().expect("an undo toast");
    shell.undo(id.clone(), token).await.unwrap();

    let v = view(&shell).await;
    let claimants: Vec<&str> = row(&v)
        .conflict
        .iter()
        .map(|c| c.connection_id.as_str())
        .collect();
    assert_eq!(claimants, [bare(X).as_str(), founded().as_str()]);
    shell.shutdown().await;
}

#[tokio::test]
async fn keeping_neither_with_no_founding_claimant_sets_it_back_to_unknown_with_an_undo() {
    let tmp = tempfile::tempdir().unwrap();
    let shell = Shell::open(tmp.path(), Recorder::default(), offline_login())
        .await
        .unwrap();
    let id = shell.create_map("Home".into()).await.unwrap();
    shell.add_home(id.clone(), HOME).await.unwrap();
    shell.connect(id.clone(), HOME, A).await.unwrap();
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
    // Two plain claims, neither founded on ABC-123.
    for far in [X, C] {
        shell.connect(id.clone(), A, far).await.unwrap();
        shell
            .force_wormhole(id.clone(), bare(far), A, Some("ABC-123".into()), None)
            .await
            .unwrap();
    }
    let before = row(&view(&shell).await).conflict.len();

    resolve(&shell, &id, None).await;

    assert!(view(&shell).await.removal.is_none(), "no preview");
    assert_eq!(
        undo_actions(&shell).last(),
        Some(&UndoAction::SetUnknown {
            sig_id: "ABC-123".into()
        })
    );
    let token = *removed_notices(&shell).last().unwrap();
    shell.undo(id.clone(), token).await.unwrap();
    assert_eq!(row(&view(&shell).await).conflict.len(), before);
    shell.shutdown().await;
}

#[tokio::test]
async fn keeping_the_later_claim_previews_removing_the_founding_one_then_undoes() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, id) = conflict(tmp.path()).await;

    resolve(&shell, &id, Some(bare(X))).await;

    let v = view(&shell).await;
    let preview = v.removal.clone().expect("the map previews the removal");
    assert_eq!(
        preview.trigger,
        RemovalTrigger::Conflict {
            system: A,
            sig_id: "ABC-123".into()
        },
        "the question shows on the row's Keep"
    );
    assert_eq!(preview.connection, founded());
    assert_eq!(preview.sig_id.as_deref(), Some("ABC-123"));
    assert_eq!(preview.systems, vec![C, B], "ordered by ID");
    assert_eq!(
        preview.repoint,
        Some(RepointPreview {
            to: Some(X),
            to_name: Some("J160837".into())
        })
    );
    assert_eq!(row(&v).conflict.len(), 2, "nothing written yet");

    shell
        .confirm_removal(id.clone(), RemovalChoice::Remove)
        .await
        .unwrap();

    let v = view(&shell).await;
    assert_eq!(shown(&v), vec![A, X, HOME]);
    assert!(row(&v).conflict.is_empty());
    assert_eq!(row(&v).far_end.as_ref().unwrap().system.id, X);

    let token = *removed_notices(&shell).last().expect("an undo toast");
    shell.undo(id.clone(), token).await.unwrap();

    assert_eq!(row(&view(&shell).await).conflict.len(), 2);
    shell.shutdown().await;
}

#[tokio::test]
async fn keeping_neither_brings_the_unknown_system_back() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, id) = conflict(tmp.path()).await;

    resolve(&shell, &id, None).await;

    let preview = view(&shell).await.removal.unwrap();
    assert_eq!(
        preview.repoint,
        Some(RepointPreview {
            to: None,
            to_name: None
        })
    );

    shell
        .confirm_removal(id.clone(), RemovalChoice::Remove)
        .await
        .unwrap();

    let v = view(&shell).await;
    assert_eq!(v.unknowns.len(), 1);
    assert!(row(&v).far_end.is_none() && row(&v).conflict.is_empty());
    assert!(shown(&v).contains(&X), "A - X stays, without the sig");
    shell.shutdown().await;
}

#[tokio::test]
async fn keeping_a_connection_that_does_not_claim_it_is_refused() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, id) = conflict(tmp.path()).await;

    let refused = shell
        .resolve_conflict(id.clone(), A, "ABC-123".into(), Some(bare(HOME)))
        .await
        .unwrap_err();

    assert_eq!(refused.kind, ErrorKind::InvalidArgument);
    assert_eq!(row(&view(&shell).await).conflict.len(), 2);
    shell.shutdown().await;
}

#[tokio::test]
async fn removing_a_conflicted_sig_previews_one_cascade_from_every_claimant() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, id) = conflict(tmp.path()).await;

    shell
        .remove_signature(id.clone(), A, "ABC-123".into())
        .await
        .unwrap();

    let preview = view(&shell).await.removal.unwrap();
    assert_eq!(preview.systems, vec![C, X, B], "ordered by ID");
    assert!(preview.connections.contains(&founded()));
    assert!(preview.connections.contains(&bare(X)));

    shell
        .confirm_removal(id.clone(), RemovalChoice::Remove)
        .await
        .unwrap();

    let v = view(&shell).await;
    assert_eq!(shown(&v), vec![A, HOME]);
    assert!(
        v.systems
            .iter()
            .find(|s| s.id == A)
            .unwrap()
            .signatures
            .is_empty()
    );
    shell.shutdown().await;
}

#[tokio::test]
async fn a_paste_removing_a_conflicted_sig_previews_one_cascade_from_every_claimant() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, id) = conflict(tmp.path()).await;

    shell
        .remove_signatures(id.clone(), A, vec!["ABC-123".into()])
        .await
        .unwrap();

    let preview = view(&shell).await.removal.unwrap();
    assert_eq!(preview.systems, vec![C, X, B], "ordered by ID");
    assert!(preview.connections.contains(&founded()));
    assert!(preview.connections.contains(&bare(X)));
    assert_eq!(preview.sig_id, None, "it doesn't lead to one system");
    shell.shutdown().await;
}

#[tokio::test]
async fn a_conflicted_row_offers_no_leads_to_and_refuses_it() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, id) = conflict(tmp.path()).await;

    assert!(!row(&view(&shell).await).can_lead_to);
    let refused = shell
        .lead_to(id.clone(), A, "ABC-123".into(), C, ConnectionPick::Decide)
        .await
        .unwrap_err();
    assert_eq!(refused.kind, ErrorKind::InvalidArgument);
    assert_eq!(
        row(&view(&shell).await).conflict.len(),
        2,
        "still conflicted"
    );

    resolve(&shell, &id, Some(founded())).await;

    assert!(row(&view(&shell).await).can_lead_to, "once it is fixed");
    shell.shutdown().await;
}
