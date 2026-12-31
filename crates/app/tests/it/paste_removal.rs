//! The Remove in a paste's offer to remove missing signatures (#92, #752):
//! one removal of them all, each claimed one with its connection.

use std::path::Path;

use crate::common::{Recorder, offline_login};
use polarized_app::Shell;
use polarized_app::topic::{
    MapView, PastePreview, RemovalChoice, RemovalOffer, RemovalPreview, RemovalTrigger, ScanGroup,
    SignatureGroup, UiMapId,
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

fn ids(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| s.to_string()).collect()
}

#[tokio::test]
async fn remove_previews_what_the_missing_signatures_take_together_and_cancel_writes_nothing() {
    let tmp = tempfile::tempdir().unwrap();
    // A's AAA-111 leads to B and BBB-222 to C, with B - C. CCC-333 is
    // unclaimed.
    let (shell, id) = map(tmp.path(), &[(HOME, A), (A, B), (A, C), (B, C)]).await;
    claim(&shell, &id, A, B, "AAA-111").await;
    claim(&shell, &id, A, C, "BBB-222").await;
    add_signature(&shell, &id, A, "CCC-333").await;
    let before = view(&shell).await;

    shell
        .remove_signatures(id.clone(), A, ids(&["AAA-111", "BBB-222", "CCC-333"]))
        .await
        .unwrap();

    let previewed = view(&shell).await;
    assert_eq!(
        previewed.removal,
        Some(RemovalPreview {
            connection: link(A, C),
            from: A,
            to: C,
            sig_id: None,
            systems: vec![],
            connections: vec![link(C, A), link(A, B)],
            lone_pins: vec![],
            paste: Some(PastePreview {
                going: ids(&["AAA-111", "BBB-222", "CCC-333"]),
            }),
            repoint: None,
            trigger: RemovalTrigger::Paste { system: A },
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
async fn confirming_takes_their_connections_and_every_missing_signature() {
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
    let preview = view(&shell).await.removal.unwrap();
    assert_eq!(preview.sig_id, None, "two signatures go");
    assert_eq!(preview.connections, vec![link(A, B)]);

    shell
        .confirm_removal(id.clone(), RemovalChoice::Remove)
        .await
        .unwrap();

    let after = view(&shell).await;
    assert_eq!(after.removal, None);
    assert_eq!(shown(&after), vec![C, A, B, HOME], "C's pin shows B");
    let left: Vec<_> = after.connections.iter().map(|c| c.id.clone()).collect();
    assert_eq!(left, vec![link(B, C), link(HOME, A)]);
    assert_eq!(signatures(&after, A), ids(&["DDD-444"]));
    assert!(signatures(&after, B).is_empty());
    shell.shutdown().await;
}

#[tokio::test]
async fn with_no_missing_signature_claimed_remove_deletes_them_at_once() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, id) = map(tmp.path(), &[(HOME, A)]).await;
    add_signature(&shell, &id, A, "CCC-333").await;

    shell
        .remove_signatures(id.clone(), A, ids(&["CCC-333"]))
        .await
        .unwrap();

    let after = view(&shell).await;
    assert_eq!(after.removal, None, "no preview");
    assert!(signatures(&after, A).is_empty());
    shell.shutdown().await;
}

/// Pastes a scan of A with wormhole signatures `present`, and returns the
/// offer to remove those it didn't contain.
async fn scan(shell: &Shell<Recorder>, id: &UiMapId, present: &[&str]) -> RemovalOffer {
    let line = |sig| format!("{sig}\tCosmic Signature\tWormhole\tUnstable Wormhole\t100.0%\t4 AU");
    let text = present.iter().map(line).collect::<Vec<_>>().join("\n");
    shell.paste_scan(id.clone(), Some(A), text).await.unwrap();
    let systems = view(shell).await.systems;
    let card = systems.into_iter().find(|s| s.id == A).unwrap();
    card.offered_for_removal.unwrap()
}

/// The question about an offer sits in the offer's popup, so it goes with it.
#[tokio::test]
async fn dismissing_the_offer_drops_its_removals_preview_but_no_other() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, id) = map(tmp.path(), &[(HOME, A), (A, B)]).await;
    claim(&shell, &id, A, B, "AAA-111").await;
    let offer = scan(&shell, &id, &["CCC-333"]).await;
    assert_eq!(offer.sig_ids, ids(&["AAA-111"]));
    let before = view(&shell).await;
    shell
        .remove_signatures(id.clone(), A, offer.sig_ids)
        .await
        .unwrap();
    assert!(view(&shell).await.removal.is_some());

    shell
        .dismiss_removal_offer(id.clone(), A, offer.id)
        .await
        .unwrap();

    let after = view(&shell).await;
    assert_eq!(after.removal, None);
    assert_eq!(shown(&after), shown(&before));
    assert_eq!(signatures(&after, A), ids(&["AAA-111", "CCC-333"]));

    // The same removal, asked from the signature's own row, stays.
    let offer = scan(&shell, &id, &["CCC-333"]).await;
    shell
        .remove_signature(id.clone(), A, "AAA-111".into())
        .await
        .unwrap();
    shell
        .dismiss_removal_offer(id.clone(), A, offer.id)
        .await
        .unwrap();
    assert!(view(&shell).await.removal.is_some());
    shell.shutdown().await;
}

/// Confirming it would remove a signature the latest scan did contain.
#[tokio::test]
async fn a_newer_scan_drops_the_preview_of_the_older_offers_removal() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, id) = map(tmp.path(), &[(HOME, A), (A, B)]).await;
    claim(&shell, &id, A, B, "AAA-111").await;
    let older = scan(&shell, &id, &["CCC-333"]).await;
    shell
        .remove_signatures(id.clone(), A, older.sig_ids)
        .await
        .unwrap();
    assert!(view(&shell).await.removal.is_some());

    let newer = scan(&shell, &id, &["AAA-111"]).await;

    assert_eq!(newer.sig_ids, ids(&["CCC-333"]));
    assert_eq!(view(&shell).await.removal, None);
    shell.shutdown().await;
}
