//! Removing a connection by hand: one cascade removal, written in one
//! commit (#84 §3, #89).

use polarized_core::{
    CascadeError, ConnectionId, MapName, ScanGroup, SigId, SignatureGroup, SignatureKey, SystemId,
    Timestamp, Wormhole,
};
use polarized_runtime::{Installation, Member, Offline, PasteScope};

const H: SystemId = SystemId(31000001);
const A: SystemId = SystemId(31000002);
const B: SystemId = SystemId(31000003);
const C: SystemId = SystemId(31000004);

async fn member(dir: &std::path::Path) -> (Installation, Member) {
    let installation = Installation::open(dir, Offline).await.unwrap();
    let member = installation
        .create_map(MapName::new("Home".into()).unwrap())
        .await
        .unwrap();
    member.add_home(H, Timestamp(1)).await.unwrap();
    (installation, member)
}

fn key(system: SystemId, sig: &str) -> SignatureKey {
    SignatureKey {
        system_id: system,
        sig_id: SigId::parse(sig).unwrap(),
    }
}

/// Adds signature `sig` in `system` and claims it for `system`'s wormhole of
/// `connection`.
async fn claim(member: &Member, connection: ConnectionId, system: SystemId, sig: &str) {
    let sig_id = SigId::parse(sig).unwrap();
    member
        .set_signature(
            system,
            sig_id.clone(),
            ScanGroup::CosmicSignature,
            SignatureGroup::Wormhole,
            None,
            Timestamp(1),
        )
        .await
        .unwrap();
    member
        .set_wormhole(
            connection,
            system,
            Wormhole {
                sig_id: Some(sig_id),
                hole_type: None,
            },
        )
        .await
        .unwrap();
}

#[tokio::test]
async fn removing_a_connection_marks_what_it_takes_in_one_commit() {
    let tmp = tempfile::tempdir().unwrap();
    let (installation, member) = member(tmp.path()).await;
    member.connect(H, A, Timestamp(1)).await.unwrap();
    let start = member.connect(A, B, Timestamp(1)).await.unwrap();
    let beyond = member.connect(B, C, Timestamp(1)).await.unwrap();
    claim(&member, start, A, "ABC-123").await;
    claim(&member, start, B, "XYZ-987").await;
    let mut status = member.status();

    let removed = member
        .remove_connection(start, None, Timestamp(9))
        .await
        .unwrap()
        .unwrap();

    assert!(status.try_recv().is_ok());
    assert!(status.try_recv().is_err(), "one commit, one Changed");
    let state = member.state().await.unwrap();
    for s in [B, C] {
        assert_eq!(state.systems[&s].removed_at, Some(Timestamp(9)), "{s}");
    }
    for s in [H, A] {
        assert_eq!(state.systems[&s].removed_at, None, "{s}");
    }
    for c in [start, beyond] {
        assert_eq!(state.connections[&c].removed_at, Some(Timestamp(9)));
    }
    // R's signature in the surviving end goes; the one in the removed
    // system is kept, hidden with it.
    assert!(!state.signatures.contains_key(&key(A, "ABC-123")));
    assert!(state.signatures.contains_key(&key(B, "XYZ-987")));
    assert_eq!(removed.marks.len(), 4);
    assert_eq!(removed.signatures.len(), 1);
    installation.shutdown().await.unwrap();
}

#[tokio::test]
async fn removing_a_connection_in_a_loop_deletes_its_signatures_at_both_ends() {
    let tmp = tempfile::tempdir().unwrap();
    let (installation, member) = member(tmp.path()).await;
    member.connect(H, A, Timestamp(1)).await.unwrap();
    member.connect(H, B, Timestamp(1)).await.unwrap();
    let start = member.connect(A, B, Timestamp(1)).await.unwrap();
    claim(&member, start, A, "ABC-123").await;
    claim(&member, start, B, "XYZ-987").await;

    member
        .remove_connection(start, None, Timestamp(9))
        .await
        .unwrap()
        .unwrap();

    let state = member.state().await.unwrap();
    assert_eq!(state.connections[&start].removed_at, Some(Timestamp(9)));
    assert_eq!(state.systems[&A].removed_at, None);
    assert_eq!(state.systems[&B].removed_at, None);
    assert!(!state.signatures.contains_key(&key(A, "ABC-123")));
    assert!(!state.signatures.contains_key(&key(B, "XYZ-987")));
    installation.shutdown().await.unwrap();
}

#[tokio::test]
async fn with_no_home_reached_the_kept_end_must_be_chosen() {
    let tmp = tempfile::tempdir().unwrap();
    let (installation, member) = member(tmp.path()).await;
    member.connect(A, B, Timestamp(1)).await.unwrap();
    let start = member.connect(B, C, Timestamp(1)).await.unwrap();
    let before = member.heads().await.unwrap();

    let refused = member
        .remove_connection(start, None, Timestamp(9))
        .await
        .unwrap();
    assert_eq!(refused, Err(CascadeError::NoHomeReached { ends: [B, C] }));
    assert_eq!(member.heads().await.unwrap(), before, "nothing written");

    member
        .remove_connection(start, Some(B), Timestamp(9))
        .await
        .unwrap()
        .unwrap();
    let state = member.state().await.unwrap();
    assert_eq!(state.systems[&C].removed_at, Some(Timestamp(9)));
    assert_eq!(state.systems[&B].removed_at, None);
    assert_eq!(state.systems[&A].removed_at, None);
    installation.shutdown().await.unwrap();
}

// ----- Removing a claimed signature (#90) -----

#[tokio::test]
async fn removing_a_claimed_signature_marks_what_its_connection_takes_in_one_commit() {
    let tmp = tempfile::tempdir().unwrap();
    let (installation, member) = member(tmp.path()).await;
    member.connect(H, A, Timestamp(1)).await.unwrap();
    let start = member.connect(A, B, Timestamp(1)).await.unwrap();
    let beyond = member.connect(B, C, Timestamp(1)).await.unwrap();
    claim(&member, start, A, "ABC-123").await;
    claim(&member, start, B, "XYZ-987").await;
    let mut status = member.status();

    // The × on B's end: the far side of the connection still goes.
    let removed = member
        .remove_claimed_signature(key(B, "XYZ-987"), Timestamp(9))
        .await
        .unwrap()
        .unwrap();

    assert!(status.try_recv().is_ok());
    assert!(status.try_recv().is_err(), "one commit, one Changed");
    let state = member.state().await.unwrap();
    for s in [B, C] {
        assert_eq!(state.systems[&s].removed_at, Some(Timestamp(9)), "{s}");
    }
    for c in [start, beyond] {
        assert_eq!(state.connections[&c].removed_at, Some(Timestamp(9)));
    }
    // Only the removed signature itself is deleted.
    assert!(!state.signatures.contains_key(&key(B, "XYZ-987")));
    assert!(state.signatures.contains_key(&key(A, "ABC-123")));
    assert_eq!(removed.marks.len(), 4);
    assert_eq!(removed.signatures.len(), 1);
    installation.shutdown().await.unwrap();
}

#[tokio::test]
async fn removing_a_claimed_signature_in_a_loop_keeps_the_far_ends_signature() {
    let tmp = tempfile::tempdir().unwrap();
    let (installation, member) = member(tmp.path()).await;
    member.connect(H, A, Timestamp(1)).await.unwrap();
    member.connect(H, B, Timestamp(1)).await.unwrap();
    let start = member.connect(A, B, Timestamp(1)).await.unwrap();
    claim(&member, start, A, "ABC-123").await;
    claim(&member, start, B, "XYZ-987").await;

    member
        .remove_claimed_signature(key(A, "ABC-123"), Timestamp(9))
        .await
        .unwrap()
        .unwrap();

    let state = member.state().await.unwrap();
    assert_eq!(state.connections[&start].removed_at, Some(Timestamp(9)));
    assert_eq!(state.systems[&A].removed_at, None);
    assert_eq!(state.systems[&B].removed_at, None);
    assert!(!state.signatures.contains_key(&key(A, "ABC-123")));
    assert!(
        state.signatures.contains_key(&key(B, "XYZ-987")),
        "it waits for a paste in B to offer removing it"
    );
    installation.shutdown().await.unwrap();
}

#[tokio::test]
async fn with_no_home_reached_the_removed_signatures_system_is_the_anchor() {
    let tmp = tempfile::tempdir().unwrap();
    let (installation, member) = member(tmp.path()).await;
    // A - B - C, cut off from H. The × on C's end of B-C keeps C and takes
    // A and B.
    member.connect(A, B, Timestamp(1)).await.unwrap();
    let start = member.connect(B, C, Timestamp(1)).await.unwrap();
    claim(&member, start, C, "XYZ-987").await;

    member
        .remove_claimed_signature(key(C, "XYZ-987"), Timestamp(9))
        .await
        .unwrap()
        .unwrap();

    let state = member.state().await.unwrap();
    assert_eq!(state.systems[&C].removed_at, None);
    assert_eq!(state.systems[&B].removed_at, Some(Timestamp(9)));
    assert_eq!(state.systems[&A].removed_at, Some(Timestamp(9)));
    assert!(!state.signatures.contains_key(&key(C, "XYZ-987")));
    installation.shutdown().await.unwrap();
}

#[tokio::test]
async fn an_unclaimed_signature_starts_no_cascade_removal() {
    let tmp = tempfile::tempdir().unwrap();
    let (installation, member) = member(tmp.path()).await;
    member.connect(H, A, Timestamp(1)).await.unwrap();
    member
        .set_signature(
            A,
            SigId::parse("ABC-123").unwrap(),
            ScanGroup::CosmicSignature,
            SignatureGroup::Wormhole,
            None,
            Timestamp(1),
        )
        .await
        .unwrap();
    let before = member.heads().await.unwrap();

    let refused = member
        .remove_claimed_signature(key(A, "ABC-123"), Timestamp(9))
        .await
        .unwrap();

    assert_eq!(refused, Err(CascadeError::NotClaimed { system: A }));
    assert_eq!(member.heads().await.unwrap(), before, "nothing written");
    installation.shutdown().await.unwrap();
}

// ----- Removing missing signatures from a paste (#92) -----

const D: SystemId = SystemId(31000005);

/// Adds unclaimed signature `sig` in `system`.
async fn unclaimed(member: &Member, system: SystemId, sig: &str) {
    member
        .set_signature(
            system,
            SigId::parse(sig).unwrap(),
            ScanGroup::CosmicSignature,
            SignatureGroup::Wormhole,
            None,
            Timestamp(1),
        )
        .await
        .unwrap();
}

fn sigs(ids: &[&str]) -> Vec<SigId> {
    ids.iter().map(|id| SigId::parse(id).unwrap()).collect()
}

#[tokio::test]
async fn removing_missing_signatures_takes_what_they_take_together_in_one_commit() {
    let tmp = tempfile::tempdir().unwrap();
    let (installation, member) = member(tmp.path()).await;
    // H - A, A - B and A - C, with B - C: each of A's signatures alone
    // leaves its far end reached through the other; together they take
    // both.
    member.connect(H, A, Timestamp(1)).await.unwrap();
    let to_b = member.connect(A, B, Timestamp(1)).await.unwrap();
    let to_c = member.connect(A, C, Timestamp(1)).await.unwrap();
    let across = member.connect(B, C, Timestamp(1)).await.unwrap();
    claim(&member, to_b, A, "AAA-111").await;
    claim(&member, to_c, A, "BBB-222").await;
    claim(&member, to_b, B, "XYZ-987").await;
    unclaimed(&member, A, "CCC-333").await;
    let mut status = member.status();

    let removed = member
        .remove_missing_signatures(
            A,
            sigs(&["AAA-111", "BBB-222", "CCC-333"]),
            PasteScope::All,
            Timestamp(9),
        )
        .await
        .unwrap()
        .unwrap();

    assert!(status.try_recv().is_ok());
    assert!(status.try_recv().is_err(), "one commit, one Changed");
    let state = member.state().await.unwrap();
    for s in [B, C] {
        assert_eq!(state.systems[&s].removed_at, Some(Timestamp(9)), "{s}");
    }
    assert_eq!(state.systems[&A].removed_at, None);
    for c in [to_b, to_c, across] {
        assert_eq!(state.connections[&c].removed_at, Some(Timestamp(9)), "{c}");
    }
    for sig in ["AAA-111", "BBB-222", "CCC-333"] {
        assert!(!state.signatures.contains_key(&key(A, sig)), "{sig}");
    }
    assert!(
        state.signatures.contains_key(&key(B, "XYZ-987")),
        "kept, hidden with its system"
    );
    assert_eq!(removed.marks.len(), 5);
    assert_eq!(removed.signatures.len(), 3);
    installation.shutdown().await.unwrap();
}

#[tokio::test]
async fn only_the_missing_signatures_that_take_no_systems_can_be_removed() {
    let tmp = tempfile::tempdir().unwrap();
    let (installation, member) = member(tmp.path()).await;
    // A's AAA-111 leads to B, which H reaches another way: it takes no
    // system. BBB-222 leads to C, a dead end: it takes C. CCC-333 is
    // unclaimed.
    member.connect(H, A, Timestamp(1)).await.unwrap();
    member.connect(H, B, Timestamp(1)).await.unwrap();
    let to_b = member.connect(A, B, Timestamp(1)).await.unwrap();
    let to_c = member.connect(A, C, Timestamp(1)).await.unwrap();
    claim(&member, to_b, A, "AAA-111").await;
    claim(&member, to_c, A, "BBB-222").await;
    unclaimed(&member, A, "CCC-333").await;
    let missing = sigs(&["AAA-111", "BBB-222", "CCC-333"]);
    let mut status = member.status();

    let removed = member
        .remove_missing_signatures(A, missing, PasteScope::OnlySparing, Timestamp(9))
        .await
        .unwrap()
        .unwrap();

    assert!(status.try_recv().is_ok());
    assert!(status.try_recv().is_err(), "one commit, one Changed");
    let state = member.state().await.unwrap();
    assert_eq!(state.connections[&to_b].removed_at, Some(Timestamp(9)));
    assert_eq!(state.connections[&to_c].removed_at, None);
    assert_eq!(state.systems[&B].removed_at, None);
    assert_eq!(state.systems[&C].removed_at, None);
    assert!(!state.signatures.contains_key(&key(A, "AAA-111")));
    assert!(!state.signatures.contains_key(&key(A, "CCC-333")));
    assert!(state.signatures.contains_key(&key(A, "BBB-222")));
    assert_eq!(removed.marks.len(), 1, "still a cascade removal, for undo");
    installation.shutdown().await.unwrap();
}

#[tokio::test]
async fn signatures_that_take_systems_only_together_are_not_all_spared() {
    let tmp = tempfile::tempdir().unwrap();
    let (installation, member) = member(tmp.path()).await;
    // H - A, A - B, A - C, B - C, C - D. Each of AAA-111 (to B) and
    // BBB-222 (to C) takes nothing alone, but not both: the first by sig ID
    // is removed, the other stays.
    member.connect(H, A, Timestamp(1)).await.unwrap();
    let to_b = member.connect(A, B, Timestamp(1)).await.unwrap();
    let to_c = member.connect(A, C, Timestamp(1)).await.unwrap();
    member.connect(B, C, Timestamp(1)).await.unwrap();
    member.connect(C, D, Timestamp(1)).await.unwrap();
    claim(&member, to_b, A, "AAA-111").await;
    claim(&member, to_c, A, "BBB-222").await;

    member
        .remove_missing_signatures(
            A,
            sigs(&["AAA-111", "BBB-222"]),
            PasteScope::OnlySparing,
            Timestamp(9),
        )
        .await
        .unwrap()
        .unwrap();

    let state = member.state().await.unwrap();
    assert_eq!(state.connections[&to_b].removed_at, Some(Timestamp(9)));
    assert_eq!(state.connections[&to_c].removed_at, None);
    for s in [B, C, D] {
        assert_eq!(state.systems[&s].removed_at, None, "{s}");
    }
    assert!(!state.signatures.contains_key(&key(A, "AAA-111")));
    assert!(state.signatures.contains_key(&key(A, "BBB-222")));
    installation.shutdown().await.unwrap();
}
