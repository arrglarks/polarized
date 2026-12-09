//! Auto-mapping: `Member::record_jump` with fixture gate data, and each
//! character's switch for a map.

use polarized_core::{ConnectionId, GateGraph, MapName, SystemId, Timestamp};
use polarized_runtime::{Installation, Member, Offline};

/// Two k-space systems joined by a stargate.
const JITA: SystemId = SystemId(30000142);
const PERIMETER: SystemId = SystemId(30000144);
/// A k-space system with no gate to either of the above.
const AMARR: SystemId = SystemId(30002187);
/// Two wormhole systems.
const J1: SystemId = SystemId(31000001);
const J2: SystemId = SystemId(31000002);

/// Fixture gate data: Jita and Perimeter are gate neighbours, nothing else.
struct Gates;

impl GateGraph for Gates {
    fn are_gate_neighbours(&self, a: SystemId, b: SystemId) -> bool {
        let pair = (a.0.min(b.0), a.0.max(b.0));
        pair == (JITA.0, PERIMETER.0)
    }
}

/// A new map "Home" with both test characters switched on.
async fn member(dir: &std::path::Path) -> (Installation, Member) {
    let installation = Installation::open(dir, Offline).await.unwrap();
    let member = installation
        .create_map_for(MapName::new("Home".into()).unwrap(), &[CHARACTER, OTHER])
        .await
        .unwrap();
    (installation, member)
}

#[tokio::test]
async fn a_jump_from_k_space_into_j_space_adds_both_systems_and_the_connection() {
    let tmp = tempfile::tempdir().unwrap();
    let (installation, member) = member(tmp.path()).await;

    let added = member
        .record_jump(JITA, J1, Timestamp(7), &Gates)
        .await
        .unwrap();

    let id = ConnectionId::new(JITA, J1).unwrap();
    assert_eq!(added, Some(id));
    let state = member.state().await.unwrap();
    assert!(state.systems.contains_key(&JITA));
    assert!(state.systems.contains_key(&J1));
    assert_eq!(state.connections[&id].first_seen, Timestamp(7));
    installation.shutdown().await.unwrap();
}

#[tokio::test]
async fn a_jump_between_wormhole_systems_is_mapped() {
    let tmp = tempfile::tempdir().unwrap();
    let (installation, member) = member(tmp.path()).await;

    let added = member
        .record_jump(J2, J1, Timestamp(7), &Gates)
        .await
        .unwrap();

    assert_eq!(added, Some(ConnectionId::new(J1, J2).unwrap()));
    assert_eq!(member.state().await.unwrap().connections.len(), 1);
    installation.shutdown().await.unwrap();
}

#[tokio::test]
async fn a_gate_jump_between_neighbouring_k_space_systems_adds_nothing() {
    let tmp = tempfile::tempdir().unwrap();
    let (installation, member) = member(tmp.path()).await;
    let mut status = member.status();

    let added = member
        .record_jump(JITA, PERIMETER, Timestamp(7), &Gates)
        .await
        .unwrap();

    assert_eq!(added, None);
    let state = member.state().await.unwrap();
    assert!(state.systems.is_empty());
    assert!(state.connections.is_empty());
    assert!(status.try_recv().is_err(), "nothing changed, nothing sent");
    installation.shutdown().await.unwrap();
}

#[tokio::test]
async fn a_jump_between_k_space_systems_without_a_gate_is_mapped() {
    let tmp = tempfile::tempdir().unwrap();
    let (installation, member) = member(tmp.path()).await;

    let added = member
        .record_jump(JITA, AMARR, Timestamp(7), &Gates)
        .await
        .unwrap();

    assert_eq!(added, Some(ConnectionId::new(JITA, AMARR).unwrap()));
    installation.shutdown().await.unwrap();
}

#[tokio::test]
async fn jumping_back_through_the_same_hole_leaves_one_connection() {
    let tmp = tempfile::tempdir().unwrap();
    let (installation, member) = member(tmp.path()).await;
    member
        .record_jump(JITA, J1, Timestamp(7), &Gates)
        .await
        .unwrap();
    let mut status = member.status();

    member
        .record_jump(J1, JITA, Timestamp(9), &Gates)
        .await
        .unwrap();

    let state = member.state().await.unwrap();
    assert_eq!(state.connections.len(), 1);
    let id = ConnectionId::new(JITA, J1).unwrap();
    assert_eq!(
        state.connections[&id].first_seen,
        Timestamp(7),
        "first seen is the first jump's"
    );
    assert!(status.try_recv().is_err(), "nothing changed, nothing sent");
    installation.shutdown().await.unwrap();
}

const CHARACTER: u64 = 2112625428;
const OTHER: u64 = 90000001;

#[tokio::test]
async fn a_map_created_here_has_only_the_given_characters_switched_on() {
    let tmp = tempfile::tempdir().unwrap();
    let installation = Installation::open(tmp.path(), Offline).await.unwrap();
    let name = MapName::new("Home".into()).unwrap();

    let member = installation
        .create_map_for(name, &[CHARACTER])
        .await
        .unwrap();

    assert!(member.is_switched_on(CHARACTER));
    assert!(!member.is_switched_on(OTHER), "nor one logged in later");
    let map_id = member.map_id();
    installation.shutdown().await.unwrap();
    let installation = Installation::open(tmp.path(), Offline).await.unwrap();
    let member = installation.member(map_id).unwrap();
    assert!(member.is_switched_on(CHARACTER));
    assert!(!member.is_switched_on(OTHER));
    installation.shutdown().await.unwrap();
}

#[tokio::test]
async fn a_switch_turned_off_stays_off_after_a_restart() {
    let tmp = tempfile::tempdir().unwrap();
    let (installation, member) = member(tmp.path()).await;
    let map_id = member.map_id();

    member.set_switch(CHARACTER, false).await.unwrap();
    assert!(!member.is_switched_on(CHARACTER));
    assert!(member.is_switched_on(OTHER), "only that character");
    installation.shutdown().await.unwrap();

    let installation = Installation::open(tmp.path(), Offline).await.unwrap();
    let member = installation.member(map_id).unwrap();
    assert!(!member.is_switched_on(CHARACTER));
    assert!(member.is_switched_on(OTHER));
    member.set_switch(CHARACTER, true).await.unwrap();
    installation.shutdown().await.unwrap();

    let installation = Installation::open(tmp.path(), Offline).await.unwrap();
    assert!(
        installation
            .member(map_id)
            .unwrap()
            .is_switched_on(CHARACTER)
    );
    installation.shutdown().await.unwrap();
}
