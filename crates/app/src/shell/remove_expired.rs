//! The option to remove expired connections automatically (#720): its switch,
//! which every member of a map shares, and the pass that removes what is due.
//!
//! Every running app does this by its own clock, with no leader, as the writes
//! merge. What is due goes by the map and the clock alone
//! ([`plan_expired_removal`](polarized_runtime::plan_expired_removal)). It is silent: no
//! notice and no undo.
//!
//! **Nothing goes by an outdated copy of a map**: it may lack a newer
//! end-of-life report, say, and so remove a live connection for everyone. So after launch a map waits until it has synced with another
//! member, or for [`SYNC_WAIT`] if none can be reached. It waits again when the
//! checks have stopped for a while, as when the computer slept. A map with no
//! other known member doesn't wait.

use std::collections::{BTreeMap, HashMap};
use std::sync::MutexGuard;
use std::time::{Duration, SystemTime};

use polarized_runtime::{MapId, Member, OnionAddr, Timestamp, plan_expired_removal};
use polarized_sde::Sde;

use super::sharing::count;
use super::{Shared, Shell, Sink, timestamp};
use crate::error::CommandError;
use crate::topic::{RemoveExpiredOutcome, UiMapId};

/// How long a map waits for a sync with another member before what is due goes
/// anyway.
const SYNC_WAIT: Duration = Duration::from_secs(10 * 60);

/// The app was asleep if a map wasn't checked for this long: it is once a
/// minute ([`CLOCK_TICK`](super::eve_scout::CLOCK_TICK)).
const ASLEEP: Duration = Duration::from_secs(5 * 60);

/// Whether each map still waits for a sync, in memory only.
#[derive(Debug, Default)]
pub(super) struct SyncWaits {
    maps: HashMap<MapId, SyncWait>,
}

#[derive(Debug)]
struct SyncWait {
    /// When the map was last checked.
    checked: SystemTime,
    /// `None` once the wait is over.
    waiting: Option<Waiting>,
}

#[derive(Debug)]
struct Waiting {
    since: SystemTime,
    /// When each peer had last synced as the wait began: that doesn't count.
    synced: BTreeMap<OnionAddr, Timestamp>,
}

impl SyncWaits {
    /// Notes that `member`'s map is checked at `at`, which can start its wait or
    /// end it, and returns whether what is due may go.
    fn check(&mut self, member: &Member, at: SystemTime) -> bool {
        let synced = last_syncs(member);
        let wait = self.maps.entry(member.map_id()).or_insert(SyncWait {
            checked: at,
            waiting: Some(Waiting {
                since: at,
                // Since launch, so all there is counts.
                synced: BTreeMap::new(),
            }),
        });
        // A clock that was set back counts as a sleep too.
        let passed = |since: SystemTime| at.duration_since(since).ok();
        if passed(wait.checked).is_none_or(|time| time >= ASLEEP) {
            wait.waiting = Some(Waiting {
                since: at,
                synced: synced.clone(),
            });
        }
        wait.checked = at;
        wait.waiting.take_if(|waiting| {
            let is_new = |(peer, at)| waiting.synced.get(peer) != Some(at);
            member.known_peers().is_empty()
                || synced.iter().any(is_new)
                || passed(waiting.since).is_some_and(|time| time >= SYNC_WAIT)
        });
        wait.waiting.is_none()
    }

    pub(super) fn forget(&mut self, map: MapId) {
        self.maps.remove(&map);
    }
}

/// When `member` last held the same map as each peer it has synced with.
fn last_syncs(member: &Member) -> BTreeMap<OnionAddr, Timestamp> {
    let peers = member.peers().into_iter();
    peers
        .filter_map(|(peer, status)| Some((peer, status.synced_at?)))
        .collect()
}

impl<S: Sink> Shell<S> {
    /// Switches removing expired connections automatically on or off for every
    /// member of `map_id`. Any member can. Off applies at once, and brings
    /// nothing back. On changes nothing yet if connections are due:
    /// [`RemoveExpiredOutcome::NeedsConfirmation`] says what would go.
    pub async fn set_remove_expired(
        &self,
        map_id: UiMapId,
        on: bool,
    ) -> Result<RemoveExpiredOutcome, CommandError> {
        let member = self.member(&map_id)?;
        let now = SystemTime::now();
        let state = member.state().await?;
        if on && !state.remove_expired.on {
            let plan = plan_expired_removal(&state, Sde::embedded(), timestamp(now));
            if !plan.removals.is_empty() {
                let model = self.model();
                let hidden = self.shared.hidden_by(&model, &member, &state, &plan.after);
                return Ok(RemoveExpiredOutcome::NeedsConfirmation {
                    connections: count(plan.removals.len()),
                    systems: count(hidden.systems.len()),
                });
            }
        }
        member.set_remove_expired(on, timestamp(now)).await?;
        Ok(RemoveExpiredOutcome::Switched)
    }

    /// Switches it on for `map_id` once the user has said yes to
    /// [`RemoveExpiredOutcome::NeedsConfirmation`], and removes what is due,
    /// unless the map still waits for a sync: then that goes after the wait.
    pub async fn confirm_remove_expired(&self, map_id: UiMapId) -> Result<(), CommandError> {
        let member = self.member(&map_id)?;
        let now = SystemTime::now();
        member.set_remove_expired(true, timestamp(now)).await?;
        self.shared.remove_expired_from(&member, now).await;
        Ok(())
    }

    /// Removes, in every map with the option on, the connections that are due
    /// at `at`, unless the map still waits for a sync.
    /// [`start_eve_scout`](Self::start_eve_scout) does this on launch and every
    /// [`CLOCK_TICK`](super::eve_scout::CLOCK_TICK).
    pub async fn remove_expired_at(&self, at: SystemTime) {
        self.shared.remove_expired(at).await;
    }
}

impl<S: Sink> Shared<S> {
    pub(super) fn sync_waits(&self) -> MutexGuard<'_, SyncWaits> {
        self.sync_waits.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// See [`Shell::remove_expired_at`].
    pub(super) async fn remove_expired(&self, at: SystemTime) {
        for member in self.installation.members() {
            self.remove_expired_from(&member, at).await;
        }
    }

    async fn remove_expired_from(&self, member: &Member, at: SystemTime) {
        if !self.sync_waits().check(member, at) {
            return;
        }
        let map = member.map_id();
        match member.remove_expired(Sde::embedded(), timestamp(at)).await {
            Ok(removed) if !removed.is_empty() => {
                eprintln!(
                    "removed {} expired connection(s) in map {map}",
                    removed.len()
                );
            }
            Ok(_) => {}
            Err(e) => eprintln!("couldn't remove expired connections in map {map}: {e}"),
        }
    }
}
