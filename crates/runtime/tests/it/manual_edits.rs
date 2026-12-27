//! Manual edits that add a system to the map when it isn't there yet: homes,
//! pins and connections, plus labels and notes.

use polarized_core::{ConnectionId, EditError, LastHome, MapName, SystemId, Timestamp};
use polarized_runtime::{Installation, Member, MemberError, Offline};

const A: SystemId = SystemId(31000001);
const B: SystemId = SystemId(31000002);
const C: SystemId = SystemId(31000003);

async fn member(dir: &std::path::Path) -> (Installation, Member) {
    let installation = Installation::open(dir, Offline).await.unwrap();
    let member = installation
        .create_map(MapName::new("Home".into()).unwrap())
        .await
        .unwrap();
    (installation, member)
}

#[tokio::test]
async fn connecting_adds_missing_systems_and_keeps_existing_ones() {
    let tmp = tempfile::tempdir().unwrap();
    let (installation, member) = member(tmp.path()).await;
    member.pin_system(A, Timestamp(1)).await.unwrap();
    member.set_label(A, Some("Staging".into())).await.unwrap();
    let mut status = member.status();

    let id = member.connect(B, A, Timestamp(5)).await.unwrap();

    assert_eq!(id, ConnectionId::new(A, B).unwrap());
    assert!(status.try_recv().is_ok());
    assert!(status.try_recv().is_err(), "one edit, one Changed");
    let state = member.state().await.unwrap();
    assert_eq!(state.systems[&A].label.as_deref(), Some("Staging"));
    assert!(state.systems[&A].pinned);
    assert_eq!(state.systems[&A].added_at, Timestamp(1));
    assert_eq!(state.systems[&B].added_at, Timestamp(5));
    assert_eq!(state.connections[&id].first_seen, Timestamp(5));

    let err = member.connect(C, C, Timestamp(6)).await.unwrap_err();
    assert!(matches!(
        err,
        MemberError::Edit(EditError::SelfConnection(_))
    ));
    assert!(!member.state().await.unwrap().systems.contains_key(&C));
    installation.shutdown().await.unwrap();
}

#[tokio::test]
async fn a_jump_restores_both_ends_and_their_connection() {
    let tmp = tempfile::tempdir().unwrap();
    let (installation, member) = member(tmp.path()).await;
    member.connect(A, B, Timestamp(1)).await.unwrap();
    let id = member.connect(B, C, Timestamp(1)).await.unwrap();
    member.set_label(C, Some("Staging".into())).await.unwrap();
    // Takes B, C and both connections.
    member
        .remove_connection(ConnectionId::new(A, B).unwrap(), Some(A), Timestamp(2))
        .await
        .unwrap()
        .unwrap();
    assert!(
        member.state().await.unwrap().systems[&C]
            .removed_at
            .is_some()
    );

    member.connect(C, B, Timestamp(9)).await.unwrap();

    let state = member.state().await.unwrap();
    assert_eq!(state.systems[&B].removed_at, None);
    assert_eq!(state.systems[&C].removed_at, None);
    assert_eq!(state.systems[&C].label.as_deref(), Some("Staging"));
    assert_eq!(state.connections[&id].removed_at, None);
    assert_eq!(
        state.connections[&id].first_seen,
        Timestamp(9),
        "a new hole"
    );
    installation.shutdown().await.unwrap();
}

#[tokio::test]
async fn a_jump_over_an_existing_unmarked_connection_writes_nothing() {
    let tmp = tempfile::tempdir().unwrap();
    let (installation, member) = member(tmp.path()).await;
    member.connect(A, B, Timestamp(1)).await.unwrap();
    let heads = member.heads().await.unwrap();

    member.connect(B, A, Timestamp(9)).await.unwrap();

    assert_eq!(member.heads().await.unwrap(), heads);
    installation.shutdown().await.unwrap();
}

#[tokio::test]
async fn pinning_or_homing_a_removed_system_brings_it_back() {
    let tmp = tempfile::tempdir().unwrap();
    let (installation, member) = member(tmp.path()).await;
    member.connect(A, B, Timestamp(1)).await.unwrap();
    let bc = member.connect(B, C, Timestamp(1)).await.unwrap();
    // Takes A, B and both connections.
    member
        .remove_connection(bc, Some(C), Timestamp(2))
        .await
        .unwrap()
        .unwrap();
    assert!(
        member.state().await.unwrap().systems[&A]
            .removed_at
            .is_some()
    );

    member.pin_system(A, Timestamp(9)).await.unwrap();
    member.add_home(B, Timestamp(9)).await.unwrap();

    let state = member.state().await.unwrap();
    assert_eq!(state.systems[&A].removed_at, None);
    assert_eq!(state.systems[&B].removed_at, None);
    assert_eq!(state.systems[&A].added_at, Timestamp(1));
    installation.shutdown().await.unwrap();
}

#[tokio::test]
async fn homes_are_added_in_order_and_the_last_one_stays() {
    let tmp = tempfile::tempdir().unwrap();
    let (installation, member) = member(tmp.path()).await;

    member.add_home(B, Timestamp(1)).await.unwrap();
    member.add_home(A, Timestamp(2)).await.unwrap();
    member.add_home(B, Timestamp(3)).await.unwrap();
    let state = member.state().await.unwrap();
    assert_eq!(state.homes.unwrap().as_slice(), [B, A]);
    assert!(state.systems.contains_key(&A));

    assert_eq!(member.remove_home(B).await.unwrap(), Ok(()));
    assert_eq!(member.remove_home(C).await.unwrap(), Ok(()));
    assert_eq!(member.remove_home(A).await.unwrap(), Err(LastHome(A)));
    assert_eq!(member.state().await.unwrap().homes.unwrap().as_slice(), [A]);
    installation.shutdown().await.unwrap();
}

#[tokio::test]
async fn labels_need_the_system_on_the_map() {
    let tmp = tempfile::tempdir().unwrap();
    let (installation, member) = member(tmp.path()).await;

    let err = member.set_label(A, Some("x".into())).await.unwrap_err();
    assert!(matches!(err, MemberError::Edit(EditError::UnknownSystem(s)) if s == A));
    let err = member.set_notes(A, Some("x".into())).await.unwrap_err();
    assert!(matches!(err, MemberError::Edit(EditError::UnknownSystem(s)) if s == A));
    installation.shutdown().await.unwrap();
}

#[tokio::test]
async fn label_and_notes_are_written_separately_and_an_unchanged_value_writes_nothing() {
    let tmp = tempfile::tempdir().unwrap();
    let (installation, member) = member(tmp.path()).await;
    member.pin_system(A, Timestamp(1)).await.unwrap();

    member.set_label(A, Some("Staging".into())).await.unwrap();
    member.set_notes(A, Some("Ask first".into())).await.unwrap();
    let state = member.state().await.unwrap();
    assert_eq!(state.systems[&A].label.as_deref(), Some("Staging"));
    assert_eq!(state.systems[&A].notes.as_deref(), Some("Ask first"));

    // Clearing one leaves the other.
    member.set_label(A, None).await.unwrap();
    let state = member.state().await.unwrap();
    assert_eq!(state.systems[&A].label, None);
    assert_eq!(state.systems[&A].notes.as_deref(), Some("Ask first"));
    assert!(state.systems[&A].pinned);

    let mut status = member.status();
    member.set_notes(A, Some("Ask first".into())).await.unwrap();
    member.set_label(A, None).await.unwrap();
    assert!(
        status.try_recv().is_err(),
        "nothing changed, nothing written"
    );
    installation.shutdown().await.unwrap();
}

#[tokio::test]
async fn an_edit_in_a_system_that_is_not_on_the_map_can_add_it_in_the_same_commit() {
    let tmp = tempfile::tempdir().unwrap();
    let (installation, member) = member(tmp.path()).await;
    let mut status = member.status();
    let scan = "ABC-123\tCosmic Signature\t\t\t12.5%\t18.04 AU\n";

    let applied = (member.adding(A, Timestamp(5)))
        .apply_scan(A, scan.into(), Timestamp(5))
        .await
        .unwrap()
        .unwrap();

    assert_eq!(applied.added.len(), 1);
    assert!(status.try_recv().is_ok());
    assert!(status.try_recv().is_err(), "one edit, one Changed");
    let state = member.state().await.unwrap();
    assert_eq!(state.systems[&A].added_at, Timestamp(5));
    assert_eq!(state.signatures.len(), 1);

    // Removed, it is restored the same way, with what it had.
    let removed = member.remove_system(A, Timestamp(6)).await.unwrap();
    assert!(removed.is_some(), "it stood alone");
    (member.adding(A, Timestamp(7)))
        .set_label(A, Some("Staging".into()))
        .await
        .unwrap();
    let state = member.state().await.unwrap();
    assert_eq!(state.systems[&A].removed_at, None);
    assert_eq!(state.systems[&A].added_at, Timestamp(5));
    assert_eq!(state.systems[&A].label.as_deref(), Some("Staging"));
    assert_eq!(state.signatures.len(), 1);

    // By a scan too, even one that finds nothing new.
    member.remove_system(A, Timestamp(8)).await.unwrap();
    let applied = (member.adding(A, Timestamp(9)))
        .apply_scan(A, scan.into(), Timestamp(9))
        .await
        .unwrap()
        .unwrap();
    assert_eq!((applied.added, applied.updated), (vec![], vec![]));
    let state = member.state().await.unwrap();
    assert_eq!(state.systems[&A].removed_at, None);
    installation.shutdown().await.unwrap();
}

#[tokio::test]
async fn an_edit_that_changes_nothing_or_is_refused_adds_no_system() {
    let tmp = tempfile::tempdir().unwrap();
    let (installation, member) = member(tmp.path()).await;
    member.pin_system(B, Timestamp(1)).await.unwrap();
    let heads = member.heads().await.unwrap();
    let adding = member.adding(A, Timestamp(5));

    adding.set_label(A, None).await.unwrap();
    let unusable = adding
        .apply_scan(A, "nothing".into(), Timestamp(5))
        .await
        .unwrap();
    assert!(unusable.is_err());
    let elsewhere = adding.set_label(C, Some("Staging".into())).await;
    assert!(matches!(
        elsewhere,
        Err(MemberError::Edit(EditError::UnknownSystem(C)))
    ));

    assert_eq!(member.heads().await.unwrap(), heads);
    let state = member.state().await.unwrap();
    assert!(state.systems[&B].pinned, "what was there before stays");
    assert_eq!(state.systems.len(), 1);
    installation.shutdown().await.unwrap();
}
