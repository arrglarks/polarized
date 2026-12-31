//! Correcting a founding signature (spec #100 §8): "Leads to" on its row
//! previews removing only the connection founded on it, which keeps the
//! signature; Remove writes it with the new place it leads, or with
//! none for "Unknown", and the undo toast takes it all back.

use std::path::Path;

use crate::common::{Recorder, offline_login};
use polarized_app::Shell;
use polarized_app::topic::{
    ConnectionPick, LeadsTo, MapView, Notice, RemovalChoice, RemovalTrigger, RepointPreview,
    ScanGroup, SignatureGroup, UiMapId, UndoAction, UtcMillis,
};

const HOME: u32 = 31000709;
const A: u32 = 31000007;
const B: u32 = 31000023;
const C: u32 = 31000001;
const X: u32 = 31000010;

/// HOME - A, A's wormhole signature ABC-123 named as leading to B, and
/// B - C beyond.
async fn chain(dir: &Path) -> (Shell<Recorder>, UiMapId) {
    let shell = Shell::open(dir, Recorder::default(), offline_login())
        .await
        .unwrap();
    let id = shell.create_map("Home".into()).await.unwrap();
    shell.add_home(id.clone(), HOME).await.unwrap();
    shell.connect(id.clone(), HOME, A).await.unwrap();
    shell
        .add_signature(
            id.clone(),
            A,
            "ABC-123".into(),
            ScanGroup::Signature,
            SignatureGroup::Wormhole,
            None,
        )
        .await
        .unwrap();
    let named = lead(&shell, &id, B).await;
    assert_eq!(named, LeadsTo::Done);
    shell.connect(id.clone(), B, C).await.unwrap();
    (shell, id)
}

async fn lead(shell: &Shell<Recorder>, id: &UiMapId, target: u32) -> LeadsTo {
    shell
        .lead_to(
            id.clone(),
            A,
            "ABC-123".into(),
            target,
            ConnectionPick::Decide,
        )
        .await
        .unwrap()
}

fn founded(to: u32) -> String {
    format!("{}:{}@{A}/ABC-123", A.min(to), A.max(to))
}

async fn view(shell: &Shell<Recorder>) -> MapView {
    shell.get_active_map_view().await.unwrap().map.unwrap()
}

fn shown(view: &MapView) -> Vec<u32> {
    let mut ids: Vec<u32> = view.systems.iter().map(|s| s.id).collect();
    ids.sort();
    ids
}

/// What the last notice's undo toast says was done.
fn last_action(shell: &Shell<Recorder>) -> UndoAction {
    match shell.sink().all::<Notice>().last() {
        Some(Notice::Undoable { action, .. }) => action.clone(),
        other => panic!("expected an Undoable notice, got {other:?}"),
    }
}

fn last_token(shell: &Shell<Recorder>) -> u32 {
    match shell.sink().all::<Notice>().last() {
        Some(Notice::Undoable { token, .. }) => *token,
        other => panic!("expected an Undoable notice, got {other:?}"),
    }
}

#[tokio::test]
async fn re_pointing_previews_the_old_hole_then_remove_names_the_new_system() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, id) = chain(tmp.path()).await;

    assert_eq!(lead(&shell, &id, X).await, LeadsTo::Previewing);

    let v = view(&shell).await;
    let preview = v.removal.clone().expect("the map previews the removal");
    assert_eq!(preview.connection, founded(B));
    assert_eq!((preview.from, preview.to), (A, B));
    assert_eq!(preview.sig_id.as_deref(), Some("ABC-123"));
    assert_eq!(
        preview.trigger,
        RemovalTrigger::LeadsTo {
            system: A,
            sig_id: "ABC-123".into()
        },
        "the question shows on the row's Leads to"
    );
    assert_eq!(preview.connections, vec![founded(B)]);
    assert_eq!(preview.systems, Vec::<u32>::new());
    assert_eq!(
        preview.repoint,
        Some(RepointPreview {
            to: Some(X),
            to_name: Some("J160837".into())
        })
    );
    assert!(shown(&v).contains(&B), "nothing written yet");

    shell
        .confirm_removal(id.clone(), RemovalChoice::Remove)
        .await
        .unwrap();

    let v = view(&shell).await;
    assert!(v.removal.is_none());
    assert_eq!(shown(&v), vec![A, X, HOME], "nothing anchors B and C");
    let row = &v.systems.iter().find(|s| s.id == A).unwrap().signatures[0];
    assert_eq!(row.sig_id, "ABC-123", "the signature is kept");
    let far = row.far_end.as_ref().unwrap();
    assert_eq!((far.system.id, far.founding), (X, true));
    assert_eq!(
        last_action(&shell),
        UndoAction::Pointed {
            sig_id: "ABC-123".into(),
            to: "J160837".into()
        }
    );

    shell.undo(id.clone(), last_token(&shell)).await.unwrap();

    let v = view(&shell).await;
    assert!(v.connections.iter().all(|c| c.id != founded(X)));
    let row = &v.systems.iter().find(|s| s.id == A).unwrap().signatures[0];
    assert_eq!(row.far_end.as_ref().unwrap().system.id, B);
    assert_eq!(shown(&v), vec![C, A, B, HOME], "nothing anchors X");
    shell.shutdown().await;
}

#[tokio::test]
async fn what_lies_beyond_the_old_hole_shows_if_it_is_anchored() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, id) = chain(tmp.path()).await;
    shell.pin_system(id.clone(), C).await.unwrap();

    lead(&shell, &id, X).await;
    (shell.confirm_removal(id.clone(), RemovalChoice::Remove))
        .await
        .unwrap();

    let v = view(&shell).await;
    assert_eq!(shown(&v), vec![C, A, X, B, HOME]);
    let between = format!("{}:{}", B.min(C), B.max(C));
    assert!(v.connections.iter().any(|c| c.id == between));
    shell.shutdown().await;
}

/// D29 of #745.
#[tokio::test]
async fn re_pointing_replaces_a_dead_connection_and_undo_brings_it_back() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, id) = chain(tmp.path()).await;
    shell.connect(id.clone(), A, X).await.unwrap();
    let dead = format!("{}:{}", A.min(X), A.max(X));
    // Long before today, so it has outlived every hole type.
    (shell.set_first_seen(id.clone(), dead.clone(), UtcMillis(0)))
        .await
        .unwrap();
    let connections_of_a = |v: MapView| -> Vec<String> {
        let of_a = v.connections.iter().filter(|c| c.a == A || c.b == A);
        of_a.map(|c| c.id.clone()).collect()
    };
    let before = connections_of_a(view(&shell).await);
    assert!(before.contains(&dead) && before.contains(&founded(B)));

    assert_eq!(lead(&shell, &id, X).await, LeadsTo::Previewing);
    (shell.confirm_removal(id.clone(), RemovalChoice::Remove))
        .await
        .unwrap();

    let after = connections_of_a(view(&shell).await);
    assert!(after.contains(&founded(X)));
    assert!(!after.contains(&dead) && !after.contains(&founded(B)));

    shell.undo(id.clone(), last_token(&shell)).await.unwrap();

    assert_eq!(connections_of_a(view(&shell).await), before);
    shell.shutdown().await;
}

#[tokio::test]
async fn re_pointing_where_it_already_leads_changes_nothing() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, id) = chain(tmp.path()).await;

    assert_eq!(lead(&shell, &id, B).await, LeadsTo::Done);

    assert!(view(&shell).await.removal.is_none());
    shell.shutdown().await;
}

#[tokio::test]
async fn choosing_unknown_previews_then_brings_the_unknown_system_back() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, id) = chain(tmp.path()).await;

    shell
        .lead_to_unknown(id.clone(), A, "ABC-123".into())
        .await
        .unwrap();

    let preview = view(&shell).await.removal.unwrap();
    assert_eq!(
        preview.repoint,
        Some(RepointPreview {
            to: None,
            to_name: None
        })
    );
    assert_eq!(preview.connection, founded(B));

    shell
        .confirm_removal(id.clone(), RemovalChoice::Remove)
        .await
        .unwrap();

    let v = view(&shell).await;
    assert_eq!(v.unknowns.len(), 1);
    assert_eq!(
        (v.unknowns[0].system, v.unknowns[0].sig_id.as_str()),
        (A, "ABC-123")
    );
    assert!(!shown(&v).contains(&B));
    assert_eq!(
        last_action(&shell),
        UndoAction::SetUnknown {
            sig_id: "ABC-123".into()
        }
    );

    shell.undo(id.clone(), last_token(&shell)).await.unwrap();

    let v = view(&shell).await;
    assert!(v.unknowns.is_empty(), "the claim is restored");
    assert!(shown(&v).contains(&B));
    shell.shutdown().await;
}

#[tokio::test]
async fn switching_the_founding_signature_in_the_connection_panel_is_at_once_and_undone() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, id) = chain(tmp.path()).await;
    shell
        .add_signature(
            id.clone(),
            A,
            "XYZ-789".into(),
            ScanGroup::Signature,
            SignatureGroup::Wormhole,
            None,
        )
        .await
        .unwrap();
    let pick = |connection: String, sig: Option<&str>| {
        shell.claim_signature(id.clone(), connection, A, sig.map(Into::into))
    };
    let ids = |v: &MapView| {
        v.connections
            .iter()
            .map(|c| c.id.clone())
            .collect::<Vec<_>>()
    };
    let before = shown(&view(&shell).await);

    let switched = pick(founded(B), Some("XYZ-789")).await.unwrap().unwrap();

    assert_eq!(switched, founded(B).replace("ABC-123", "XYZ-789"));
    let v = view(&shell).await;
    assert!(v.removal.is_none(), "no question");
    assert_eq!(shown(&v), before, "nothing beyond it goes");
    assert!(ids(&v).contains(&switched) && !ids(&v).contains(&founded(B)));
    assert_eq!(v.unknowns.len(), 1);
    assert_eq!(v.unknowns[0].sig_id, "ABC-123");
    assert_eq!(
        last_action(&shell),
        UndoAction::Switched {
            from: "ABC-123".into(),
            to: "XYZ-789".into()
        }
    );

    shell.undo(id.clone(), last_token(&shell)).await.unwrap();
    assert!(ids(&view(&shell).await).contains(&founded(B)));

    // "none": the pair's bare connection, which the right one then claims.
    let bare = pick(founded(B), None).await.unwrap().unwrap();
    assert_eq!(bare, format!("{}:{}", A.min(B), A.max(B)));
    assert_eq!(view(&shell).await.unknowns.len(), 2);
    assert_eq!(
        last_action(&shell),
        UndoAction::SetUnknown {
            sig_id: "ABC-123".into()
        }
    );
    let kept = pick(bare.clone(), Some("XYZ-789")).await.unwrap();
    assert_eq!(kept, None, "a plain claim keeps the ID");
    let v = view(&shell).await;
    assert!(ids(&v).contains(&bare));
    assert_eq!(v.unknowns.len(), 1);
    shell.shutdown().await;
}

/// Un-claiming can leave a jump's connection as one with the hole a
/// signature founded (ADR 0010), which the view then lists it under.
#[tokio::test]
async fn unclaiming_says_which_connection_it_is_then_shown_as() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, id) = chain(tmp.path()).await;
    shell
        .add_signature(
            id.clone(),
            A,
            "XYZ-789".into(),
            ScanGroup::Signature,
            SignatureGroup::Wormhole,
            None,
        )
        .await
        .unwrap();
    let pick = |connection: String, sig: Option<&str>| {
        shell.claim_signature(id.clone(), connection, A, sig.map(Into::into))
    };
    let between = |v: &MapView| {
        let ids = v.connections.iter().map(|c| c.id.clone());
        ids.filter(|id| id.starts_with(&format!("{}:{}", A.min(B), A.max(B))))
            .collect::<Vec<_>>()
    };
    let bare = pick(founded(B), None).await.unwrap().unwrap();
    assert_eq!(pick(bare.clone(), Some("XYZ-789")).await.unwrap(), None);
    assert_eq!(lead(&shell, &id, B).await, LeadsTo::Done);
    assert_eq!(between(&view(&shell).await), [bare.clone(), founded(B)]);

    let shown_as = pick(bare, None).await.unwrap();

    assert_eq!(shown_as, Some(founded(B)));
    assert_eq!(between(&view(&shell).await), [founded(B)]);
    shell.shutdown().await;
}
