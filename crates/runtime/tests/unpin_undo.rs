//! Undoing an Unpin (#335, ADR 0016 rule 13): one commit that syncs to
//! every member like any edit, putting the pin back only if it is still off.

mod common;

use common::{Dirs, converge, shared_map};
use polarized_core::{SystemId, Timestamp};
use polarized_runtime::{MemoryNetwork, Status};

const H: SystemId = SystemId(31000001);
const JITA: SystemId = SystemId(30000142);

/// How many commits `status` has reported since it was taken.
fn commits(status: &mut tokio::sync::broadcast::Receiver<Status>) -> usize {
    let mut changed = 0;
    while let Ok(s) = status.try_recv() {
        changed += usize::from(matches!(s, Status::Changed { .. }));
    }
    changed
}

#[tokio::test]
async fn undoing_an_unpin_is_one_commit_and_a_second_member_sees_the_pin() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, b, map_b) = shared_map(&network, &dirs).await;
    map_a.add_home(H, Timestamp(1)).await.unwrap();
    map_a.pin_system(JITA, Timestamp(1)).await.unwrap();
    let unpinned = map_a.unpin_system(JITA).await.unwrap();
    converge(&[&map_a, &map_b]).await;
    assert!(!map_b.state().await.unwrap().systems[&JITA].pinned);
    let mut status = map_a.status();

    map_a.undo_unpin(unpinned).await.unwrap();

    assert_eq!(commits(&mut status), 1, "one commit, one Changed");
    converge(&[&map_a, &map_b]).await;
    assert!(map_b.state().await.unwrap().systems[&JITA].pinned);
    a.installation.shutdown().await.unwrap();
    b.installation.shutdown().await.unwrap();
}

#[tokio::test]
async fn undoing_an_unpin_a_peer_has_pinned_again_writes_nothing() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, b, map_b) = shared_map(&network, &dirs).await;
    map_a.add_home(H, Timestamp(1)).await.unwrap();
    map_a.pin_system(JITA, Timestamp(1)).await.unwrap();
    let unpinned = map_a.unpin_system(JITA).await.unwrap();
    converge(&[&map_a, &map_b]).await;
    map_b.pin_system(JITA, Timestamp(2)).await.unwrap();
    converge(&[&map_a, &map_b]).await;
    let mut status = map_a.status();

    map_a.undo_unpin(unpinned).await.unwrap();

    assert_eq!(commits(&mut status), 0, "nothing left to undo");
    assert!(map_a.state().await.unwrap().systems[&JITA].pinned);
    a.installation.shutdown().await.unwrap();
    b.installation.shutdown().await.unwrap();
}
