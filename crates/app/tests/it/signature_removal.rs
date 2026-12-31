//! The × on a signature's row (#90, #752): a claimed signature previews its
//! removal, which takes the connection that claims it; an unclaimed one goes
//! at once.

use std::path::Path;

use crate::common::{Recorder, offline_login};
use polarized_app::Shell;
use polarized_app::topic::{
    MapView, RemovalChoice, RemovalPreview, RemovalTrigger, ScanGroup, SignatureGroup, UiMapId,
};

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

#[tokio::test]
async fn the_x_on_a_claimed_signature_previews_and_cancel_leaves_the_map_untouched() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, id) = map(tmp.path(), &[(HOME, A), (A, B), (B, C)]).await;
    claim(&shell, &id, B, A, "XYZ-987").await;
    let before = view(&shell).await;

    shell
        .remove_signature(id.clone(), B, "XYZ-987".into())
        .await
        .unwrap();

    let previewed = view(&shell).await;
    assert_eq!(
        previewed.removal,
        Some(RemovalPreview {
            connection: link(A, B),
            from: B,
            to: A,
            sig_id: Some("XYZ-987".into()),
            systems: vec![],
            connections: vec![link(A, B)],
            lone_pins: vec![],
            paste: None,
            repoint: None,
            trigger: RemovalTrigger::Signature {
                system: B,
                sig_id: "XYZ-987".into()
            },
        })
    );
    assert_eq!(
        MapView {
            removal: None,
            ..previewed
        },
        before,
        "nothing written by a preview"
    );

    shell.cancel_removal(id.clone()).await.unwrap();
    assert_eq!(view(&shell).await, before);
    shell.shutdown().await;
}

#[tokio::test]
async fn remove_takes_its_connection_and_the_signature_at_the_far_end() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, id) = map(tmp.path(), &[(HOME, A), (HOME, B), (A, B)]).await;
    claim(&shell, &id, A, B, "ABC-123").await;
    claim(&shell, &id, B, A, "XYZ-987").await;

    shell
        .remove_signature(id.clone(), A, "ABC-123".into())
        .await
        .unwrap();
    let preview = view(&shell).await.removal.unwrap();
    assert_eq!((preview.from, preview.to), (A, B));
    shell
        .confirm_removal(id.clone(), RemovalChoice::Remove)
        .await
        .unwrap();

    let after = view(&shell).await;
    assert_eq!(after.removal, None);
    assert_eq!(shown(&after), vec![A, B, HOME]);
    assert!(!after.connections.iter().any(|c| c.id == link(A, B)));
    assert!(signatures(&after, A).is_empty());
    assert!(signatures(&after, B).is_empty());
    assert_eq!(after.unknowns, vec![], "no unknown system is left for them");
    shell.shutdown().await;
}

#[tokio::test]
async fn the_x_on_an_unclaimed_signature_removes_it_at_once() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, id) = map(tmp.path(), &[(HOME, A)]).await;
    add_signature(&shell, &id, A, "ABC-123").await;

    shell
        .remove_signature(id.clone(), A, "ABC-123".into())
        .await
        .unwrap();

    let after = view(&shell).await;
    assert_eq!(after.removal, None, "no preview");
    assert!(signatures(&after, A).is_empty());
    shell.shutdown().await;
}
