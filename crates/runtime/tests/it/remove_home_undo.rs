//! Undoing a Remove home (D23 of #745) in a map without an owner key: the
//! system goes back to the end of the home list as it is by then. `gate` has
//! the same for signed homes.

use crate::common::{Dirs, Node, converge, name, shared_map};
use polarized_core::{EditError, SystemId, Timestamp};
use polarized_runtime::{Member, MemberError, MemoryNetwork, RemovedHome};

const A: SystemId = SystemId(31000007);
const B: SystemId = SystemId(31000023);
const C: SystemId = SystemId(30000142);
const D: SystemId = SystemId(30002187);

async fn homes(member: &Member) -> Vec<SystemId> {
    let homes = member.state().await.unwrap().homes;
    homes.map(Vec::from).unwrap_or_default()
}

async fn add_homes(member: &Member, homes: &[SystemId]) {
    for &home in homes {
        member.add_home(home, Timestamp(1)).await.unwrap();
    }
}

async fn remove_home(member: &Member, home: SystemId) -> RemovedHome {
    let removed = member.remove_home(home).await.unwrap().unwrap();
    removed.expect("it was a home")
}

#[tokio::test]
async fn undo_adds_the_home_to_the_end_and_keeps_the_homes_a_peer_changed_since() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, b, map_b) = shared_map(&network, &dirs).await;
    add_homes(&map_a, &[A, B, C]).await;
    let removed = remove_home(&map_a, A).await;
    converge(&[&map_a, &map_b]).await;
    remove_home(&map_b, B).await;
    add_homes(&map_b, &[D]).await;
    converge(&[&map_a, &map_b]).await;

    map_a.undo_remove_home(removed).await.unwrap();

    assert_eq!(homes(&map_a).await, [C, D, A]);
    converge(&[&map_a, &map_b]).await;
    assert_eq!(homes(&map_b).await, [C, D, A]);
    a.installation.shutdown().await.unwrap();
    b.installation.shutdown().await.unwrap();
}

#[tokio::test]
async fn undo_does_nothing_if_the_system_is_a_home_again() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, b, map_b) = shared_map(&network, &dirs).await;
    add_homes(&map_a, &[A, B]).await;
    let removed = remove_home(&map_a, A).await;
    converge(&[&map_a, &map_b]).await;
    add_homes(&map_b, &[A, C]).await;
    converge(&[&map_a, &map_b]).await;
    let before = map_a.state().await.unwrap();

    map_a.undo_remove_home(removed).await.unwrap();

    assert_eq!(homes(&map_a).await, [B, A, C]);
    assert_eq!(map_a.state().await.unwrap(), before);
    a.installation.shutdown().await.unwrap();
    b.installation.shutdown().await.unwrap();
}

#[tokio::test]
async fn undo_does_nothing_if_the_system_has_an_old_mark_by_now() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, b, _map_b) = shared_map(&network, &dirs).await;
    add_homes(&map_a, &[A, B]).await;
    let removed = remove_home(&map_a, A).await;
    // As an earlier version left it, offline until now.
    map_a.mark_system_removed(A, Timestamp(2)).await.unwrap();
    let before = map_a.state().await.unwrap();

    map_a.undo_remove_home(removed).await.unwrap();

    assert_eq!(homes(&map_a).await, [B]);
    assert_eq!(map_a.state().await.unwrap(), before);
    a.installation.shutdown().await.unwrap();
    b.installation.shutdown().await.unwrap();
}

/// The pin is its own edit, also if it was set before or taken off since.
#[tokio::test]
async fn undo_leaves_the_pin_on_the_system_as_it_is() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, b, _map_b) = shared_map(&network, &dirs).await;
    add_homes(&map_a, &[A, B]).await;
    map_a.pin_system(A, Timestamp(1)).await.unwrap();
    let removed = remove_home(&map_a, A).await;
    map_a.unpin_system(A).await.unwrap();

    map_a.undo_remove_home(removed).await.unwrap();

    assert_eq!(homes(&map_a).await, [B, A]);
    assert!(!map_a.state().await.unwrap().systems[&A].pinned);
    a.installation.shutdown().await.unwrap();
    b.installation.shutdown().await.unwrap();
}

/// Nothing starts a new epoch of a map yet, so another map, which is always in
/// another epoch, stands in for it.
#[tokio::test]
async fn undo_is_refused_in_another_epoch() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let node = Node::open(&network, &dirs, "a").await;
    let map = node.installation.create_map(name("Chain")).await.unwrap();
    add_homes(&map, &[A, B]).await;
    let removed = remove_home(&map, A).await;
    let rebased = node.installation.create_map(name("Chain")).await.unwrap();
    add_homes(&rebased, &[B]).await;
    rebased.pin_system(A, Timestamp(1)).await.unwrap();
    assert_ne!(rebased.epoch(), map.epoch());

    let refused = rebased.undo_remove_home(removed).await;

    assert!(matches!(
        refused,
        Err(MemberError::Edit(EditError::OtherEpoch))
    ));
    assert_eq!(homes(&rebased).await, [B]);
    node.installation.shutdown().await.unwrap();
}
