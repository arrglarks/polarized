//! EVE-Scout's feed (spec #131 §1, §12.4–12.5): polled on one 5-minute
//! tick for the whole installation, its freshness pushed in the
//! `installation` topic for the Network menu. Each good copy is imported
//! into every map (§2.3–§5.1, §11.2, #235), as imported connections. A map
//! takes the entries that touch a chain with an anchor, so the online
//! characters this installation knows of decide too which it adds, unless
//! their location is hidden from the map (D38 of #745). Nothing else here
//! depends on them.
//!
//! Imports whose entry has left the feed are retired (§7, #236), silently:
//! by each map's own clock, on launch before the first fetch and every
//! [`CLOCK_TICK`] after, through any outage; and by absence from each good
//! copy, against the newest copy this installation has seen listing each
//! connection ([`Listings`], kept in memory only). A failed poll retires
//! nothing.
//!
//! Each map has a shared switch (§9, #240). While a map has it off, its
//! imports are retired with `/source_off_at` by the clock pass, and
//! nothing is imported into it. While no map has it on (counting a gated
//! map only while this installation may import into it), nothing is
//! fetched at all.
//!
//! Members share the load (ADR 0015): each import notes when its copy was
//! fetched in the map, and while every map this installation imports into
//! notes a recent fetch by another member, this installation doesn't fetch
//! ([`PeerFetches`], [`polarized_eve_scout::Feed::peers_fetched`]).

use std::collections::{BTreeSet, HashMap};
use std::sync::{Arc, MutexGuard};
use std::time::{Duration, SystemTime};

use polarized_eve_scout::{Entry, FeedCopy, Polled};
use polarized_gate::EsiAffiliations;
use polarized_runtime::{Listings, MapId, Member, SystemId, Timestamp, Verdict, import_on};
use polarized_sde::Sde;

use super::{POLL_TICK, Shared, Shell, Sink, timestamp};
use crate::topic::{EveScoutFeed, Notice};

impl<S: Sink> Shell<S> {
    /// Fetches EVE-Scout's feed as at `at`, if it is due (once every
    /// [`polarized_eve_scout::POLL_INTERVAL`] for the installation), pushes
    /// the `installation` topic if its freshness changed, and imports a
    /// good copy into every map.
    /// [`start_eve_scout`](Self::start_eve_scout) does this every
    /// [`POLL_TICK`].
    pub async fn poll_eve_scout_at(&self, at: SystemTime) {
        self.shared.poll_eve_scout(at).await
    }

    /// Retires, in every map, the imports the map's own clock judges
    /// Expired as at `at` (spec #131 §7.2), with no fetch.
    /// [`start_eve_scout`](Self::start_eve_scout) does this on launch and
    /// every [`CLOCK_TICK`].
    pub async fn retire_eve_scout_at(&self, at: SystemTime) {
        self.shared.retire_by_clock(at).await
    }

    /// Polls EVE-Scout's feed every [`POLL_TICK`] until shutdown. Each poll
    /// fetches only when due. Retires expired imports first, so on launch
    /// before any fetch, and then every [`CLOCK_TICK`]. The same check removes
    /// the expired connections of maps that have that option on (see
    /// [`remove_expired`](super::remove_expired)).
    pub fn start_eve_scout(&self) {
        let shared = self.shared.clone();
        self.tasks().push(tokio::spawn(async move {
            loop {
                let now = SystemTime::now();
                if shared.retiring().clock_due(now) {
                    // First, as an import can keep two entries of its pair from
                    // being one hole. Without it, a live one of them could be
                    // taken to be as old as the other.
                    shared.remove_expired(now).await;
                    shared.retire_by_clock(now).await;
                }
                shared.poll_eve_scout(now).await;
                tokio::time::sleep(POLL_TICK).await;
            }
        }));
    }

    /// The newest good copy of EVE-Scout's feed since launch: its checked
    /// entries and when EVE-Scout generated it.
    pub fn eve_scout_copy(&self) -> Option<Arc<FeedCopy>> {
        self.shared.eve_scout.latest()
    }
}

/// How often each map's clock is checked for expired imports and other expired
/// connections.
pub const CLOCK_TICK: Duration = Duration::from_secs(60);

/// What retiring imports remembers on this installation, never in a map.
#[derive(Debug, Default)]
pub(super) struct Retiring {
    /// The newest copy seen listing each imported connection.
    listings: Arc<Listings>,
    /// When the clock was last checked.
    clock_checked: Option<SystemTime>,
}

impl Retiring {
    /// Whether the clock is due a check at `now`, noting it as checked.
    fn clock_due(&mut self, now: SystemTime) -> bool {
        let due = self
            .clock_checked
            .and_then(|at| now.duration_since(at).ok())
            .is_none_or(|since| since >= CLOCK_TICK);
        if due {
            self.clock_checked = Some(now);
        }
        due
    }
}

/// When this installation first saw each map's latest note of a fetch
/// (ADR 0015), kept in memory only. A note counts from the time it gives
/// or the time it was first seen here, whichever is earlier, so a member
/// whose clock runs ahead can't hold off everyone else's fetches.
#[derive(Debug, Default)]
pub(super) struct PeerFetches {
    seen: HashMap<MapId, (Timestamp, SystemTime)>,
}

impl PeerFetches {
    /// When `map`'s note of a fetch, `noted`, counts from, seeing it at
    /// `now`.
    fn counted(
        &mut self,
        map: MapId,
        noted: Option<Timestamp>,
        now: SystemTime,
    ) -> Option<SystemTime> {
        let Some(noted) = noted else {
            self.seen.remove(&map);
            return None;
        };
        let (_, first_seen) = *self
            .seen
            .entry(map)
            .and_modify(|(seen, at)| {
                if *seen != noted {
                    *seen = noted;
                    *at = now;
                }
            })
            .or_insert((noted, now));
        Some(system_time(noted).min(first_seen))
    }
}

impl<S: Sink> Shared<S> {
    fn retiring(&self) -> MutexGuard<'_, Retiring> {
        self.retiring.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn peer_fetches(&self) -> MutexGuard<'_, PeerFetches> {
        self.peer_fetches.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Retires every map's imports its clock judges Expired at `at`.
    async fn retire_by_clock(&self, at: SystemTime) {
        for member in self.installation.members() {
            self.retire(&member, at, None).await;
        }
    }

    /// Retires `member`'s imports that have left the feed as at `at`: by
    /// the clock, and by absence from `copy` if given (spec #131 §7).
    async fn retire(
        &self,
        member: &Member,
        at: SystemTime,
        copy: Option<(Timestamp, Arc<Listings>)>,
    ) {
        match member
            .retire_eve_scout(Sde::embedded(), timestamp(at), copy)
            .await
        {
            Ok(retired) if !retired.is_empty() => eprintln!(
                "retired {} imported connection(s) in map {}",
                retired.len(),
                member.map_id()
            ),
            Ok(_) => {}
            // Silent (§7.4): no notice, as for every other retirement.
            Err(e) => eprintln!(
                "couldn't retire imported connections in map {}: {e}",
                member.map_id()
            ),
        }
    }

    async fn poll_eve_scout(&self, at: SystemTime) {
        // No fetch at all while no map takes the feed (§1.2, §11.2): the
        // next tick after one turns it on, or a gate character passes,
        // fetches, being due.
        let Some(peers) = self.importing(at).await else {
            return;
        };
        self.eve_scout.peers_fetched(peers);
        let polled = self.eve_scout.poll(at).await;
        self.push_freshness();
        if let Polled::Fetched(copy) = polled {
            self.import_eve_scout(&copy, at).await;
        }
    }

    /// Pushes the `installation` topic if the feed's freshness changed: by
    /// a poll, or by another member's fetch.
    fn push_freshness(&self) {
        let state = EveScoutFeed::from(self.eve_scout.freshness());
        let mut model = self.model();
        if model.eve_scout != state {
            model.eve_scout = state;
            self.sink.emit(&model.installation());
        }
    }

    /// Whether any map of the installation has the import on (spec #131
    /// §9.1) and this installation may import into it (§11.2), and if so
    /// when other members last fetched for all of those maps (ADR 0015):
    /// the oldest of their notes, or `None` while any of them notes no
    /// fetch. A map that hasn't arrived yet can't take imports.
    async fn importing(&self, at: SystemTime) -> Option<Option<SystemTime>> {
        let mut importing = false;
        let mut oldest: Option<Option<SystemTime>> = None;
        for member in self.installation.members() {
            let Ok(state) = member.state().await else {
                continue;
            };
            if !import_on(&state) || !self.may_import(&member, at).await {
                continue;
            }
            importing = true;
            let counted =
                self.peer_fetches()
                    .counted(member.map_id(), state.eve_scout_fetched_at, at);
            oldest = Some(match oldest {
                None => counted,
                Some(so_far) => so_far.zip(counted).map(|(a, b)| a.min(b)),
            });
        }
        importing.then(|| oldest.flatten())
    }

    /// Imports `copy` into every map this installation may import into,
    /// then retires what the copy leaves out there (spec #131 §7.2). Other
    /// maps are only retired by their clock. A written import reaches the
    /// view through the map's status watcher.
    async fn import_eve_scout(&self, copy: &FeedCopy, at: SystemTime) {
        let entries: Arc<[Entry]> = copy.entries.clone().into();
        let listings = {
            let mut retiring = self.retiring();
            Arc::make_mut(&mut retiring.listings)
                .record(copy.generated_at, copy.listed.iter().copied());
            retiring.listings.clone()
        };
        for member in self.installation.members() {
            if !self.may_import(&member, at).await {
                self.retire(&member, at, None).await;
                continue;
            }
            let online = self.online_for_imports(&member);
            match member
                .import_eve_scout(entries.clone(), online, timestamp(at))
                .await
            {
                Ok(plan) => {
                    let created = plan.created().count();
                    if created > 0 {
                        eprintln!(
                            "added {created} imported connection(s) to map {}",
                            member.map_id()
                        );
                    }
                }
                Err(e) => self.sink.emit(&Notice::BackgroundFailure {
                    message: format!("Imported connections couldn't be added from EVE-Scout: {e}"),
                }),
            }
            self.retire(&member, at, Some((copy.generated_at, listings.clone())))
                .await;
        }
    }

    /// The systems with an online character in them that `member`'s map takes
    /// imports for, active or not (D38 of #745).
    fn online_for_imports(&self, member: &Member) -> BTreeSet<SystemId> {
        let model = self.model();
        let placed = self.placed(&model, member, model.maps.get(&member.map_id()));
        placed.online_for_imports(&self.characters.list())
    }

    /// Whether this installation imports into `member`'s map (spec #131
    /// §11.2): always into an open map, and into a gated one only while a
    /// gate character switched on for it passes its access policy (checked
    /// through the map's affiliation cache, so ESI is asked only when an
    /// answer is stale).
    async fn may_import(&self, member: &Member, at: SystemTime) -> bool {
        if member.policy().is_none() {
            return true;
        }
        let switched_on = member.switched_on();
        if switched_on.is_empty() {
            return false;
        }
        let lookup = EsiAffiliations(&*self.poller);
        match member.check_affiliations(&lookup, &switched_on, at).await {
            Ok(Some(checked)) => checked.values().any(|c| c.verdict == Verdict::Passes),
            Ok(None) => true,
            Err(_) => false,
        }
    }
}

fn system_time(at: Timestamp) -> SystemTime {
    match u64::try_from(at.0) {
        Ok(millis) => SystemTime::UNIX_EPOCH + Duration::from_millis(millis),
        Err(_) => SystemTime::UNIX_EPOCH - Duration::from_millis(at.0.unsigned_abs()),
    }
}
