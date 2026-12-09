//! Undoing a cascade removal (#84 §7, #91): one commit that syncs to every
//! member like any edit.

mod common;

use common::{Dirs, converge, shared_map};
use polarized_core::{SystemId, Timestamp};
use polarized_runtime::{MemoryNetwork, Status};

const H: SystemId = SystemId(31000001);
const A: SystemId = SystemId(31000002);
const B: SystemId = SystemId(31000003);

#[tokio::test]
async fn an_undo_is_one_commit_and_a_second_member_sees_the_restore_after_sync() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, b, map_b) = shared_map(&network, &dirs).await;
    map_a.add_home(H, Timestamp(1)).await.unwrap();
    map_a.connect(H, A, Timestamp(1)).await.unwrap();
    let start = map_a.connect(A, B, Timestamp(1)).await.unwrap();
    let removed = map_a
        .remove_connection(start, None, Timestamp(9))
        .await
        .unwrap()
        .unwrap();
    converge(&[&map_a, &map_b]).await;
    let state = map_b.state().await.unwrap();
    assert!(state.systems[&B].removed_at.is_some());
    let mut status = map_a.status();

    map_a.undo_removal(removed).await.unwrap();

    let mut changed = 0;
    while let Ok(s) = status.try_recv() {
        changed += usize::from(matches!(s, Status::Changed { .. }));
    }
    assert_eq!(changed, 1, "one commit, one Changed");
    converge(&[&map_a, &map_b]).await;
    let state = map_b.state().await.unwrap();
    assert_eq!(state.systems[&B].removed_at, None);
    assert_eq!(state.connections[&start].removed_at, None);
    a.installation.shutdown().await.unwrap();
    b.installation.shutdown().await.unwrap();
}
