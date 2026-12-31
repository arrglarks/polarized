//! Removing a connection, a claimed signature or a paste's missing ones: only
//! connections and signatures go, in one commit (ADR 0011, #752). What each
//! takes is tested in `polarized-core`.

use std::collections::BTreeSet;

use crate::common::NoGates;
use polarized_core::{
    CascadeError, ConnectionId, MapName, MapState, ScanGroup, SigId, SignatureGroup, SignatureKey,
    SystemId, Timestamp, Wormhole,
};
use polarized_runtime::{Installation, Member, Offline};

const H: SystemId = SystemId(31000001);
const A: SystemId = SystemId(31000002);
const B: SystemId = SystemId(31000003);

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
        .add_signature(
            system,
            sig_id,
            ScanGroup::CosmicSignature,
            SignatureGroup::Wormhole,
            None,
            Timestamp(1),
        )
        .await
        .unwrap();
    member
        .force_wormhole(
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

/// Adds unclaimed signature `sig` in `system`.
async fn unclaimed(member: &Member, system: SystemId, sig: &str) {
    member
        .add_signature(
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

/// H - A - B, A - B claimed at both ends. Returns H - A and A - B.
async fn chain(member: &Member) -> (ConnectionId, ConnectionId) {
    let way = member.connect(H, A, Timestamp(1), &NoGates).await.unwrap();
    let start = member.connect(A, B, Timestamp(1), &NoGates).await.unwrap();
    claim(member, start, A, "ABC-123").await;
    claim(member, start, B, "XYZ-987").await;
    (way, start)
}

fn no_system_is_removed(state: &MapState) -> bool {
    state.systems.values().all(|s| s.removed_at.is_none())
}

#[tokio::test]
async fn removing_a_connection_is_one_commit() {
    let tmp = tempfile::tempdir().unwrap();
    let (installation, member) = member(tmp.path()).await;
    let (way, start) = chain(&member).await;
    let mut status = member.status();

    let removed = member
        .remove_connection(start, Timestamp(9))
        .await
        .unwrap()
        .unwrap();

    assert!(status.try_recv().is_ok());
    assert!(status.try_recv().is_err(), "one commit, one Changed");
    let state = member.state().await.unwrap();
    assert_eq!(state.connections[&start].removed_at, Some(Timestamp(9)));
    assert_eq!(state.connections[&way].removed_at, None);
    assert!(no_system_is_removed(&state));
    assert!(state.signatures.is_empty(), "gone at both ends");
    assert_eq!(removed.marks.len(), 1);
    assert_eq!(removed.signatures.len(), 2);

    // Off the map, it can't be removed again.
    let before = member.heads().await.unwrap();
    let refused = member.remove_connection(start, Timestamp(10)).await;
    assert_eq!(refused.unwrap(), Err(CascadeError::NotOnMap(start)));
    assert_eq!(member.heads().await.unwrap(), before, "nothing written");
    installation.shutdown().await.unwrap();
}

#[tokio::test]
async fn removing_a_claimed_signature_is_one_commit() {
    let tmp = tempfile::tempdir().unwrap();
    let (installation, member) = member(tmp.path()).await;
    let (way, start) = chain(&member).await;
    let mut status = member.status();

    let removed = member
        .remove_claimed_signature(key(B, "XYZ-987"), Timestamp(9))
        .await
        .unwrap()
        .unwrap();

    assert!(status.try_recv().is_ok());
    assert!(status.try_recv().is_err(), "one commit, one Changed");
    let state = member.state().await.unwrap();
    assert_eq!(state.connections[&start].removed_at, Some(Timestamp(9)));
    assert_eq!(state.connections[&way].removed_at, None);
    assert!(no_system_is_removed(&state));
    assert!(state.signatures.is_empty(), "gone at both ends");
    assert_eq!(removed.marks.len(), 1);
    assert_eq!(removed.signatures.len(), 2);
    installation.shutdown().await.unwrap();
}

#[tokio::test]
async fn an_unclaimed_signature_takes_no_connection() {
    let tmp = tempfile::tempdir().unwrap();
    let (installation, member) = member(tmp.path()).await;
    member.connect(H, A, Timestamp(1), &NoGates).await.unwrap();
    unclaimed(&member, A, "ABC-123").await;
    let before = member.heads().await.unwrap();

    let refused = member
        .remove_claimed_signature(key(A, "ABC-123"), Timestamp(9))
        .await
        .unwrap();

    assert_eq!(refused, Err(CascadeError::NotClaimed { system: A }));
    assert_eq!(member.heads().await.unwrap(), before, "nothing written");
    installation.shutdown().await.unwrap();
}

#[tokio::test]
async fn removing_missing_signatures_is_one_commit() {
    let tmp = tempfile::tempdir().unwrap();
    let (installation, member) = member(tmp.path()).await;
    let (way, start) = chain(&member).await;
    claim(&member, way, A, "AAA-111").await;
    unclaimed(&member, A, "CCC-333").await;
    unclaimed(&member, A, "DDD-444").await;
    let missing = ["AAA-111", "ABC-123", "CCC-333"].map(|id| SigId::parse(id).unwrap());
    let mut status = member.status();

    let removed = member
        .remove_missing_signatures(A, BTreeSet::from(missing), Timestamp(9))
        .await
        .unwrap()
        .unwrap();

    assert!(status.try_recv().is_ok());
    assert!(status.try_recv().is_err(), "one commit, one Changed");
    let state = member.state().await.unwrap();
    for c in [way, start] {
        assert_eq!(state.connections[&c].removed_at, Some(Timestamp(9)), "{c}");
    }
    assert!(no_system_is_removed(&state));
    let left: Vec<_> = state.signatures.keys().copied().collect();
    assert_eq!(left, [key(A, "DDD-444")]);
    assert_eq!(removed.marks.len(), 2);
    assert_eq!(removed.signatures.len(), 4);
    installation.shutdown().await.unwrap();
}

/// Imports an EVE-Scout entry `id` from Thera's `hub_sig` into `far`'s
/// `far_sig` (spec #131), and returns its connection.
async fn import(
    member: &Member,
    id: u64,
    hub_sig: &str,
    far: SystemId,
    far_sig: &str,
) -> ConnectionId {
    let entry = polarized_core::Entry {
        id: polarized_core::EntryId(id),
        hub: SystemId(31000005),
        hub_sig: SigId::parse(hub_sig).unwrap(),
        far,
        far_sig: SigId::parse(far_sig).unwrap(),
        wh_type: polarized_core::HoleType::parse("Q063").unwrap(),
        exits_outward: true,
        created_at: Timestamp(2),
        updated_at: Timestamp(2),
        expires_at: Timestamp(100_000_000),
        lifetime: std::time::Duration::from_secs(16 * 3600),
    };
    member
        .import_eve_scout(vec![entry.clone()].into(), BTreeSet::new(), Timestamp(3))
        .await
        .unwrap();
    entry.connection_id()
}

#[tokio::test]
async fn a_member_removing_an_imports_signature_keeps_the_import_away() {
    let tmp = tempfile::tempdir().unwrap();
    let (installation, member) = member(tmp.path()).await;
    let id = import(&member, 7, "THE-001", H, "HHH-001").await;

    member
        .remove_claimed_signature(key(H, "HHH-001"), Timestamp(9))
        .await
        .unwrap()
        .unwrap();

    // The feed still lists it.
    import(&member, 7, "THE-001", H, "HHH-001").await;
    let c = &member.state().await.unwrap().connections[&id];
    assert_eq!(c.removed_at, Some(Timestamp(9)));
    installation.shutdown().await.unwrap();
}

#[tokio::test]
async fn removing_the_connection_before_an_import_leaves_the_import() {
    let tmp = tempfile::tempdir().unwrap();
    let (installation, member) = member(tmp.path()).await;
    let way = member.connect(H, A, Timestamp(1), &NoGates).await.unwrap();
    let id = import(&member, 8, "THE-002", A, "AAA-002").await;

    member
        .remove_connection(way, Timestamp(9))
        .await
        .unwrap()
        .unwrap();

    let c = &member.state().await.unwrap().connections[&id];
    assert_eq!(c.removed_at, None);
    installation.shutdown().await.unwrap();
}
