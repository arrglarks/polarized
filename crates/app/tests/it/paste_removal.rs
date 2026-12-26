//! The Remove in a paste's offer to remove missing signatures (#92, #84
//! §1.1, §3, §6): one cascade removal of what the missing claimed
//! signatures take together, with a second choice to remove only those that
//! take no systems.

use std::path::Path;

use crate::common::{Recorder, offline_login};
use polarized_app::topic::{
    MapView, PastePreview, PasteScope, RemovalChoice, RemovalOffer, RemovalPreview, RemovalTrigger,
    ScanGroup, SignatureGroup, UiMapId,
};
use polarized_app::{ErrorKind, Shell};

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
    // A's AAA-111 leads to B and BBB-222 to C, with B - C: each alone
    // leaves its far end reached through the other, together they take
    // both. CCC-333 is unclaimed.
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
            systems: vec![C, B],
            connections: vec![link(C, A), link(C, B), link(A, B)],
            lone_pins: vec![],
            keep: None,
            paste: Some(PastePreview {
                missing: ids(&["AAA-111", "BBB-222", "CCC-333"]),
                // AAA-111 alone takes nothing; BBB-222 then would take both.
                sparing: Some(ids(&["AAA-111", "CCC-333"])),
                going: ids(&["AAA-111", "BBB-222", "CCC-333"]),
                scope: PasteScope::All,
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
async fn confirming_marks_what_they_take_and_deletes_every_missing_signature() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, id) = map(tmp.path(), &[(HOME, A), (A, B), (B, C)]).await;
    claim(&shell, &id, A, B, "AAA-111").await;
    add_signature(&shell, &id, A, "CCC-333").await;
    add_signature(&shell, &id, A, "DDD-444").await;

    shell
        .remove_signatures(id.clone(), A, ids(&["AAA-111", "CCC-333"]))
        .await
        .unwrap();
    let preview = view(&shell).await.removal.unwrap();
    assert_eq!(preview.sig_id, None, "two signatures go");
    assert_eq!(preview.systems, vec![C, B]);
    assert_eq!(
        preview.paste.unwrap().sparing,
        Some(ids(&["CCC-333"])),
        "an unclaimed signature takes no systems"
    );

    shell
        .confirm_removal(id.clone(), RemovalChoice::Remove)
        .await
        .unwrap();

    let after = view(&shell).await;
    assert_eq!(after.removal, None);
    assert_eq!(shown(&after), vec![A, HOME]);
    assert_eq!(signatures(&after, A), ids(&["DDD-444"]));
    shell.shutdown().await;
}

#[tokio::test]
async fn the_second_choice_removes_only_the_missing_signatures_that_take_no_systems() {
    let tmp = tempfile::tempdir().unwrap();
    // AAA-111 leads to B, which HOME reaches another way; BBB-222 leads to
    // C, a dead end. CCC-333 is unclaimed.
    let (shell, id) = map(tmp.path(), &[(HOME, A), (HOME, B), (A, B), (A, C)]).await;
    claim(&shell, &id, A, B, "AAA-111").await;
    claim(&shell, &id, A, C, "BBB-222").await;
    add_signature(&shell, &id, A, "CCC-333").await;
    let missing = ids(&["AAA-111", "BBB-222", "CCC-333"]);
    shell
        .remove_signatures(id.clone(), A, missing.clone())
        .await
        .unwrap();
    let all = view(&shell).await.removal.unwrap();
    assert_eq!(all.systems, vec![C]);
    assert_eq!(
        all.paste.unwrap().sparing,
        Some(ids(&["AAA-111", "CCC-333"]))
    );

    shell
        .preview_missing_removal(id.clone(), A, missing.clone(), PasteScope::OnlySparing)
        .await
        .unwrap();

    let only = view(&shell).await.removal.unwrap();
    assert_eq!(only.systems, Vec::<u32>::new());
    assert_eq!(only.connections, vec![link(A, B)]);
    assert_eq!((only.connection, only.to), (link(A, B), B));
    assert_eq!(
        only.paste,
        Some(PastePreview {
            missing,
            sparing: Some(ids(&["AAA-111", "CCC-333"])),
            going: ids(&["AAA-111", "CCC-333"]),
            scope: PasteScope::OnlySparing,
        })
    );

    shell
        .confirm_removal(id.clone(), RemovalChoice::Paste(PasteScope::OnlySparing))
        .await
        .unwrap();

    let after = view(&shell).await;
    assert_eq!(after.removal, None);
    assert!(shown(&after).contains(&C));
    assert!(!after.connections.iter().any(|c| c.id == link(A, B)));
    assert!(after.connections.iter().any(|c| c.id == link(A, C)));
    assert_eq!(signatures(&after, A), ids(&["BBB-222"]));
    shell.shutdown().await;
}

#[tokio::test]
async fn there_is_no_second_choice_when_every_missing_signature_takes_systems() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, id) = map(tmp.path(), &[(HOME, A), (A, B), (A, C)]).await;
    claim(&shell, &id, A, B, "AAA-111").await;
    claim(&shell, &id, A, C, "BBB-222").await;

    shell
        .remove_signatures(id.clone(), A, ids(&["AAA-111", "BBB-222"]))
        .await
        .unwrap();

    let preview = view(&shell).await.removal.unwrap();
    assert_eq!(preview.systems, vec![C, B]);
    assert_eq!(preview.paste.unwrap().sparing, None);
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

/// AAA-111 leads to B, which HOME reaches another way; BBB-222 leads to C,
/// a dead end; CCC-333 is unclaimed. Remove previews all three.
async fn split_offer(dir: &Path) -> (Shell<Recorder>, UiMapId, Vec<String>) {
    let (shell, id) = map(dir, &[(HOME, A), (HOME, B), (A, B), (A, C)]).await;
    claim(&shell, &id, A, B, "AAA-111").await;
    claim(&shell, &id, A, C, "BBB-222").await;
    add_signature(&shell, &id, A, "CCC-333").await;
    let missing = ids(&["AAA-111", "BBB-222", "CCC-333"]);
    shell
        .remove_signatures(id.clone(), A, missing.clone())
        .await
        .unwrap();
    (shell, id, missing)
}

#[tokio::test]
async fn all_missing_removes_every_one_whichever_set_was_previewed() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, id, missing) = split_offer(tmp.path()).await;
    shell
        .preview_missing_removal(id.clone(), A, missing, PasteScope::OnlySparing)
        .await
        .unwrap();

    shell
        .confirm_removal(id.clone(), RemovalChoice::Paste(PasteScope::All))
        .await
        .unwrap();

    let after = view(&shell).await;
    assert!(!shown(&after).contains(&C), "BBB-222's C goes too");
    assert!(signatures(&after, A).is_empty());
    shell.shutdown().await;
}

#[tokio::test]
async fn only_those_taking_no_systems_is_confirmed_in_one_call() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, id, _) = split_offer(tmp.path()).await;

    shell
        .confirm_removal(id.clone(), RemovalChoice::Paste(PasteScope::OnlySparing))
        .await
        .unwrap();

    let after = view(&shell).await;
    assert!(shown(&after).contains(&C));
    assert_eq!(signatures(&after, A), ids(&["BBB-222"]));
    shell.shutdown().await;
}

#[tokio::test]
async fn an_alternative_the_removal_doesnt_offer_is_refused() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, id, _) = split_offer(tmp.path()).await;
    let before = view(&shell).await;

    let err = shell
        .confirm_removal(id.clone(), RemovalChoice::Keep(A))
        .await
        .unwrap_err();

    assert_eq!(err.kind, ErrorKind::InvalidArgument);
    assert_eq!(view(&shell).await, before, "nothing is written");
    shell.shutdown().await;
}
