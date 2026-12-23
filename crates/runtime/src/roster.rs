//! Keeps this member's characters on the map's roster (ADR 0017).

use std::collections::BTreeMap;
use std::sync::Weak;

use polarized_core::{RosterEntry, Timestamp};
use polarized_store::DataDir;
use tokio::sync::watch;

use crate::member::Member;
use crate::{MemberError, now};

/// Puts each of this installation's characters on the roster the first time
/// it is switched on in `member`'s map, and on start those that are switched
/// on and missing. Never takes one off: only leaving the map does.
///
/// An entry names this member by its onion address and goes in the map's
/// document, so it waits until the map's service is up and the map has
/// arrived. Runs until `closing`, or until the member's actor stops.
pub(crate) async fn keep_roster(
    member: Member,
    data_dir: Weak<DataDir>,
    mut closing: watch::Receiver<bool>,
) {
    tokio::select! {
        () = add_switched_on(member, data_dir) => {}
        _ = closing.wait_for(|c| *c) => {}
    }
}

async fn add_switched_on(member: Member, data_dir: Weak<DataDir>) {
    let mut switches = member.switches_changed();
    let mut own_addr = member.own_addr();
    let mut status = member.own_status();
    // Switched on, but not written yet: name and when, by character ID.
    let mut waiting: BTreeMap<u64, (String, Timestamp)> = BTreeMap::new();
    loop {
        switches.borrow_and_update();
        // Not held on to: the data directory's lock goes with it.
        let Some(characters) = data_dir.upgrade().map(|d| d.installation().characters) else {
            return;
        };
        for c in characters {
            if member.is_switched_on(c.id) {
                waiting.entry(c.id).or_insert_with(|| (c.name, now()));
            }
        }
        let me = own_addr.borrow_and_update().clone();
        if let Some(me) = &me
            && !waiting.is_empty()
        {
            let entries = waiting
                .iter()
                .map(|(&character_id, (name, joined_at))| RosterEntry {
                    character_id,
                    name: name.clone(),
                    member: me.as_str().to_owned(),
                    joined_at: *joined_at,
                })
                .collect();
            match member.add_to_roster(entries).await {
                Ok(()) => waiting.clear(),
                Err(MemberError::Stopped) => return,
                // The map hasn't arrived, or the disk failed: tried again
                // when the map next changes.
                Err(_) => {}
            }
        }
        tokio::select! {
            Ok(()) = switches.changed() => {}
            Ok(()) = own_addr.changed() => {}
            _ = status.recv(), if me.is_some() && !waiting.is_empty() => {}
            else => return,
        }
    }
}
