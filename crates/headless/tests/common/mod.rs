//! Helpers shared by the headless member's integration tests.

use std::time::Duration;

use polarized_runtime::{Member, OnionAddr, Status};
use tokio::sync::broadcast;

/// Waits until `peer` has all that `member` has written so far. `status` is
/// `member`'s, subscribed to before its last edit.
///
/// A `Synced` from before that edit says nothing about it, and one may
/// still be unread, or come between subscribing and the edit (#470). Only
/// one after the edit's `Changed` counts.
pub async fn synced_with(
    member: &Member,
    status: &mut broadcast::Receiver<Status>,
    peer: &OnionAddr,
) {
    let written = member.heads().await.unwrap();
    tokio::time::timeout(Duration::from_secs(20), async {
        let mut seen = false;
        loop {
            match status.recv().await.unwrap() {
                Status::Changed { heads } => seen |= heads == written,
                Status::Synced { peer: with, .. } if seen && with == *peer => break,
                _ => {}
            }
        }
    })
    .await
    .expect("the edit synced with the peer");
}
