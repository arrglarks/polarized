//! Each map's affiliation cache (ADR 0014): which corporation and
//! alliance its characters are in, kept on disk, and checked against the
//! map's access policy each time it is used.
//!
//! - A **fresh** entry (under [`AFFILIATION_FRESH_FOR`] old, or longer if
//!   ESI's `Expires` said so) is used without asking ESI.
//! - Every other character asked about is looked up in **one** call to the
//!   [`AffiliationLookup`], for this map only.
//! - If ESI can't be reached, an entry whose last good check is under
//!   [`AFFILIATION_GRACE`] old is still used ([`Checked::in_grace`]). An
//!   older one, or a character never verified, is
//!   [`Verdict::Unverifiable`].
//! - A character ESI calls invalid is [`Verdict::NotAllowed`] and isn't
//!   cached.
//!
//! The runtime has no ESI code: the app hands it ESI's
//! `/characters/affiliation` as an [`AffiliationLookup`].

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use polarized_core::AccessPolicy;
use polarized_net::BoxFuture;
use polarized_store::{AffiliationRecord, StoreError, read_affiliations, write_affiliations};

use crate::gate::RecheckTiming;
use crate::unix_millis::{from_millis, millis, to_the_millisecond};

/// How long a lookup's answer is used without asking ESI again, unless ESI's
/// `Expires` is later.
pub const AFFILIATION_FRESH_FOR: Duration = Duration::from_secs(60 * 60);

/// How long after its last good check a character keeps its verdict while
/// ESI can't be reached.
pub const AFFILIATION_GRACE: Duration = Duration::from_secs(24 * 60 * 60);

/// A character's corporation and alliance, as ESI reported them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CharacterAffiliation {
    pub character_id: u64,
    pub corporation_id: u32,
    pub alliance_id: Option<u32>,
}

/// What one lookup found.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LookedUp {
    pub found: Vec<CharacterAffiliation>,
    /// Characters ESI refused as invalid IDs.
    pub invalid: Vec<u64>,
    /// ESI's `Expires` for the answer, if it gave one.
    pub expires: Option<SystemTime>,
}

/// ESI couldn't be reached (or is paused for its error limit).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LookupUnreachable;

/// Looks characters' corporations and alliances up, over the clear net
/// (`polarized_esi::Poller::affiliations` in the app).
pub trait AffiliationLookup: Send + Sync {
    /// Looks up every one of `character_ids`, as of `now`.
    fn look_up<'a>(
        &'a self,
        character_ids: &'a [u64],
        now: SystemTime,
    ) -> BoxFuture<'a, Result<LookedUp, LookupUnreachable>>;
}

/// A cached corporation and alliance.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CachedAffiliation {
    pub corporation_id: u32,
    pub alliance_id: Option<u32>,
    /// When ESI last answered for the character.
    pub checked_at: SystemTime,
    /// Until when that answer is used without asking ESI.
    pub fresh_until: SystemTime,
}

/// Whether a character passes the access policy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Passes,
    /// Its corporation and alliance aren't in the policy, or ESI calls it
    /// invalid.
    NotAllowed,
    /// ESI couldn't be reached, or left it out of its answer, and no recent
    /// check applies.
    Unverifiable,
    /// The map's ACL is on and doesn't list it (ADR 0018). Only the gate
    /// gives this, and without asking ESI: the affiliation cache never
    /// holds it.
    NotAdmitted,
}

/// One character's check.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Checked {
    pub verdict: Verdict,
    /// The entry the verdict came from, if any.
    pub affiliation: Option<CachedAffiliation>,
    /// ESI couldn't be reached, so the verdict rests on a check up to
    /// [`AFFILIATION_GRACE`] old.
    pub in_grace: bool,
}

/// A map's one affiliation cache, opened on first use, shared by its member
/// (switching characters on) and its network task (the gate step), so both
/// read and write the same entries.
pub(crate) type SharedCache = std::sync::Arc<tokio::sync::Mutex<Option<AffiliationCache>>>;

/// Checks `character_ids` against `policy` at `now` through a map's
/// shared `cache`, opening it from `map_dir` first if needed; new answers
/// stay fresh as `timing` says. The cache is held only to read and to
/// record entries, never while ESI is asked, so other checks of the map go
/// on meanwhile.
pub(crate) async fn check_shared(
    cache: &SharedCache,
    map_dir: &Path,
    lookup: &dyn AffiliationLookup,
    policy: &AccessPolicy,
    character_ids: &[u64],
    now: SystemTime,
    timing: RecheckTiming,
) -> Result<BTreeMap<u64, Checked>, StoreError> {
    let stale = opened(&mut *cache.lock().await, map_dir)?.stale(character_ids, now);
    let answer = if stale.is_empty() {
        None
    } else {
        Some(lookup.look_up(&stale, to_the_millisecond(now)).await)
    };
    opened(&mut *cache.lock().await, map_dir)?.settle(
        policy,
        character_ids,
        &stale,
        answer,
        now,
        timing,
    )
}

/// The cache in `slot`, opened from `map_dir` first if it isn't yet (or a
/// last open failed).
pub(crate) fn opened<'a>(
    slot: &'a mut Option<AffiliationCache>,
    map_dir: &Path,
) -> Result<&'a mut AffiliationCache, StoreError> {
    match slot {
        Some(cache) => Ok(cache),
        empty => Ok(empty.insert(AffiliationCache::open(map_dir)?)),
    }
}

/// One map's affiliation cache, in `maps/<map_id>/affiliations.json`.
#[derive(Debug)]
pub struct AffiliationCache {
    dir: PathBuf,
    entries: BTreeMap<u64, CachedAffiliation>,
}

impl AffiliationCache {
    /// Loads the cache kept in `map_dir` (the map's directory), or an empty
    /// one.
    pub fn open(map_dir: &Path) -> Result<Self, StoreError> {
        let entries = read_affiliations(map_dir)?
            .into_iter()
            .map(|(id, r)| {
                let entry = CachedAffiliation {
                    corporation_id: r.corporation_id,
                    alliance_id: r.alliance_id,
                    checked_at: from_millis(r.checked_at),
                    fresh_until: from_millis(r.fresh_until),
                };
                (id, entry)
            })
            .collect();
        Ok(Self {
            dir: map_dir.to_owned(),
            entries,
        })
    }

    /// What is cached for `character_id`.
    pub fn get(&self, character_id: u64) -> Option<CachedAffiliation> {
        self.entries.get(&character_id).copied()
    }

    /// Whether `character_id` has an entry that is fresh at `now`.
    pub fn is_fresh(&self, character_id: u64, now: SystemTime) -> bool {
        self.entries
            .get(&character_id)
            .is_some_and(|e| now < e.fresh_until)
    }

    /// Checks `character_ids` against `policy` at `now`: from the cache for
    /// fresh entries, and from one call to `lookup` for the rest. New
    /// answers are saved before this returns; the error is a failed save.
    ///
    /// The map's own checks go through [`check_shared`], which doesn't hold
    /// the cache while ESI is asked.
    #[cfg(feature = "fixtures")]
    pub async fn check(
        &mut self,
        lookup: &dyn AffiliationLookup,
        policy: &AccessPolicy,
        character_ids: &[u64],
        now: SystemTime,
    ) -> Result<BTreeMap<u64, Checked>, StoreError> {
        let stale = self.stale(character_ids, now);
        let answer = if stale.is_empty() {
            None
        } else {
            Some(lookup.look_up(&stale, to_the_millisecond(now)).await)
        };
        self.settle(
            policy,
            character_ids,
            &stale,
            answer,
            now,
            RecheckTiming::Standard,
        )
    }

    /// The characters among `character_ids` without a fresh entry at
    /// `now`: the ones a check asks ESI about, in one lookup.
    pub(crate) fn stale(&self, character_ids: &[u64], now: SystemTime) -> Vec<u64> {
        let wanted: BTreeSet<u64> = character_ids.iter().copied().collect();
        wanted
            .into_iter()
            .filter(|id| !self.is_fresh(*id, now))
            .collect()
    }

    /// Finishes a check of `character_ids` at `now`, given ESI's `answer`
    /// about the `stale` ones (`None` if none were). New answers are saved
    /// before this returns, fresh as `timing` says; the error is a failed
    /// save.
    ///
    /// A stale character ESI left out of its answer (neither found nor
    /// invalid) counts as not reached: it keeps its entry only within the
    /// grace period.
    pub(crate) fn settle(
        &mut self,
        policy: &AccessPolicy,
        character_ids: &[u64],
        stale: &[u64],
        answer: Option<Result<LookedUp, LookupUnreachable>>,
        now: SystemTime,
        timing: RecheckTiming,
    ) -> Result<BTreeMap<u64, Checked>, StoreError> {
        let wanted: BTreeSet<u64> = character_ids.iter().copied().collect();
        let mut unreached: BTreeSet<u64> = stale.iter().copied().collect();
        let mut invalid = BTreeSet::new();
        // Kept to the millisecond, as on disk.
        let now = to_the_millisecond(now);
        if let Some(Ok(looked_up)) = answer {
            let fresh_until = timing.fresh_until(now, looked_up.expires);
            for found in looked_up.found {
                if !wanted.contains(&found.character_id) {
                    continue;
                }
                let entry = CachedAffiliation {
                    corporation_id: found.corporation_id,
                    alliance_id: found.alliance_id,
                    checked_at: now,
                    fresh_until,
                };
                self.entries.insert(found.character_id, entry);
                unreached.remove(&found.character_id);
            }
            for id in looked_up.invalid {
                self.entries.remove(&id);
                unreached.remove(&id);
                invalid.insert(id);
            }
            self.save()?;
        }
        Ok(wanted
            .into_iter()
            .map(|id| {
                let checked = if invalid.contains(&id) {
                    Checked {
                        verdict: Verdict::NotAllowed,
                        affiliation: None,
                        in_grace: false,
                    }
                } else {
                    self.verdict(id, policy, now, unreached.contains(&id))
                };
                (id, checked)
            })
            .collect())
    }

    /// `id`'s verdict from its entry. `unreachable`: ESI couldn't be asked
    /// about it, so only an entry within the grace period counts.
    fn verdict(
        &self,
        id: u64,
        policy: &AccessPolicy,
        now: SystemTime,
        unreachable: bool,
    ) -> Checked {
        let entry = self.get(id);
        let usable = entry.filter(|e| {
            !unreachable
                || now
                    .duration_since(e.checked_at)
                    .is_ok_and(|age| age < AFFILIATION_GRACE)
                || now < e.checked_at
        });
        let Some(usable) = usable else {
            return Checked {
                verdict: Verdict::Unverifiable,
                affiliation: entry,
                in_grace: false,
            };
        };
        let verdict = if policy.passes(usable.corporation_id, usable.alliance_id) {
            Verdict::Passes
        } else {
            Verdict::NotAllowed
        };
        Checked {
            verdict,
            affiliation: Some(usable),
            in_grace: unreachable,
        }
    }

    fn save(&self) -> Result<(), StoreError> {
        let records = self
            .entries
            .iter()
            .map(|(id, e)| {
                let record = AffiliationRecord {
                    corporation_id: e.corporation_id,
                    alliance_id: e.alliance_id,
                    checked_at: millis(e.checked_at),
                    fresh_until: millis(e.fresh_until),
                };
                (*id, record)
            })
            .collect();
        write_affiliations(&self.dir, &records)
    }
}
