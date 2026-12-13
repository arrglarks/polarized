//! Checking characters' corporations and alliances against an access policy,
//! through a map's affiliation cache, against the fake ESI.
//!
//! Each check is given the time it runs at, so tests step through hours
//! without waiting.

use std::collections::BTreeMap;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use polarized_esi::Poller;
use polarized_esi::fake::FakeSso;
use polarized_runtime::{
    AFFILIATION_FRESH_FOR, AFFILIATION_GRACE, AccessPolicy, AffiliationCache, AffiliationLookup,
    BoxFuture, CharacterAffiliation, Checked, Installation, LookedUp, LookupUnreachable, Offline,
    Verdict,
};

const ARR: u64 = 2112625428;
const BEE: u64 = 90000001;
const CEE: u64 = 90000002;
const CORP: u32 = 98000001;
const OTHER_CORP: u32 = 98000002;
const ALLIANCE: u32 = 99000001;

fn corp_policy() -> AccessPolicy {
    AccessPolicy::new(vec![CORP], vec![]).unwrap()
}

/// ESI's public routes, as the app will hand them to the runtime.
struct Esi(Poller);

impl AffiliationLookup for Esi {
    fn look_up<'a>(
        &'a self,
        character_ids: &'a [u64],
        now: SystemTime,
    ) -> BoxFuture<'a, Result<LookedUp, LookupUnreachable>> {
        Box::pin(async move {
            let found = self
                .0
                .affiliations(character_ids, now)
                .await
                .map_err(|_| LookupUnreachable)?;
            Ok(LookedUp {
                found: found
                    .found
                    .iter()
                    .map(|a| CharacterAffiliation {
                        character_id: a.character_id,
                        corporation_id: a.corporation_id,
                        alliance_id: a.alliance_id,
                    })
                    .collect(),
                invalid: found.invalid,
                expires: found.expires,
            })
        })
    }
}

struct Setup {
    sso: FakeSso,
    esi: Esi,
    dir: tempfile::TempDir,
    start: SystemTime,
}

impl Setup {
    async fn new() -> Self {
        let sso = FakeSso::start().await;
        let esi = Esi(Poller::new(sso.esi_config()));
        let now_secs = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs();
        Self {
            sso,
            esi,
            dir: tempfile::tempdir().unwrap(),
            // Whole seconds, as the cache keeps times to the millisecond.
            start: UNIX_EPOCH + Duration::from_secs(now_secs),
        }
    }

    fn cache(&self) -> AffiliationCache {
        AffiliationCache::open(self.dir.path()).unwrap()
    }

    async fn check_at(
        &self,
        cache: &mut AffiliationCache,
        policy: &AccessPolicy,
        ids: &[u64],
        after: Duration,
    ) -> BTreeMap<u64, Verdict> {
        cache
            .check(&self.esi, policy, ids, self.start + after)
            .await
            .unwrap()
            .into_iter()
            .map(|(id, checked)| (id, checked.verdict))
            .collect()
    }

    /// How many affiliation lookups ESI has had, and the IDs of each.
    fn lookups(&self) -> Vec<Vec<u64>> {
        self.sso.public_requests().iter().map(|r| r.ids()).collect()
    }
}

fn mins(n: u64) -> Duration {
    Duration::from_secs(n * 60)
}

fn hours(n: u64) -> Duration {
    mins(n * 60)
}

#[tokio::test]
async fn a_never_verified_character_is_looked_up_and_checked_against_the_policy() {
    let setup = Setup::new().await;
    setup.sso.set_affiliation(ARR, CORP, None);
    setup.sso.set_affiliation(BEE, OTHER_CORP, Some(ALLIANCE));
    setup.sso.set_affiliation(CEE, OTHER_CORP, None);
    let mut cache = setup.cache();
    let policy = AccessPolicy::new(vec![CORP], vec![ALLIANCE]).unwrap();

    let verdicts = setup
        .check_at(&mut cache, &policy, &[ARR, BEE, CEE], mins(0))
        .await;

    assert_eq!(
        verdicts,
        BTreeMap::from([
            (ARR, Verdict::Passes),
            (BEE, Verdict::Passes),
            (CEE, Verdict::NotAllowed),
        ])
    );
    assert_eq!(
        setup.lookups(),
        vec![vec![BEE, CEE, ARR]],
        "one lookup, by ID"
    );
}

#[tokio::test]
async fn a_fresh_entry_is_used_without_asking_esi() {
    let setup = Setup::new().await;
    setup.sso.set_affiliation(ARR, CORP, None);
    let mut cache = setup.cache();
    setup
        .check_at(&mut cache, &corp_policy(), &[ARR], mins(0))
        .await;
    setup.sso.set_affiliation(ARR, OTHER_CORP, None);

    let verdicts = setup
        .check_at(&mut cache, &corp_policy(), &[ARR], mins(59))
        .await;

    assert_eq!(verdicts[&ARR], Verdict::Passes, "the cached corp");
    assert_eq!(setup.lookups().len(), 1);
}

#[tokio::test]
async fn a_stale_entry_is_looked_up_again() {
    let setup = Setup::new().await;
    setup.sso.set_affiliation(ARR, CORP, None);
    setup.sso.set_affiliation(BEE, CORP, None);
    let mut cache = setup.cache();
    setup
        .check_at(&mut cache, &corp_policy(), &[ARR], mins(0))
        .await;
    setup
        .check_at(&mut cache, &corp_policy(), &[BEE], mins(30))
        .await;
    setup.sso.set_affiliation(ARR, OTHER_CORP, None);

    let verdicts = setup
        .check_at(&mut cache, &corp_policy(), &[ARR, BEE], mins(61))
        .await;

    assert_eq!(verdicts[&ARR], Verdict::NotAllowed, "left the corp");
    assert_eq!(verdicts[&BEE], Verdict::Passes);
    assert_eq!(
        setup.lookups(),
        vec![vec![ARR], vec![BEE], vec![ARR]],
        "only the stale entry is asked again"
    );
    let checked = cache.get(ARR).unwrap();
    assert_eq!(checked.corporation_id, OTHER_CORP);
    assert_eq!(checked.checked_at, setup.start + mins(61));
}

#[tokio::test]
async fn the_policy_is_checked_against_the_cache_each_time() {
    let setup = Setup::new().await;
    setup.sso.set_affiliation(ARR, CORP, Some(ALLIANCE));
    let mut cache = setup.cache();
    setup
        .check_at(&mut cache, &corp_policy(), &[ARR], mins(0))
        .await;

    let other = AccessPolicy::new(vec![OTHER_CORP], vec![]).unwrap();
    let verdicts = setup.check_at(&mut cache, &other, &[ARR], mins(1)).await;

    assert_eq!(verdicts[&ARR], Verdict::NotAllowed);
    assert_eq!(setup.lookups().len(), 1);
}

#[tokio::test]
async fn while_esi_is_down_a_check_under_24_hours_old_keeps_passing() {
    let setup = Setup::new().await;
    setup.sso.set_affiliation(ARR, CORP, None);
    setup.sso.set_affiliation(BEE, OTHER_CORP, None);
    let mut cache = setup.cache();
    setup
        .check_at(&mut cache, &corp_policy(), &[ARR, BEE], mins(0))
        .await;
    setup.sso.set_public_down(true);

    let checked = cache
        .check(
            &setup.esi,
            &corp_policy(),
            &[ARR, BEE],
            setup.start + hours(23),
        )
        .await
        .unwrap();

    assert_eq!(
        checked[&ARR],
        Checked {
            verdict: Verdict::Passes,
            affiliation: cache.get(ARR),
            in_grace: true,
        }
    );
    assert_eq!(
        checked[&BEE].verdict,
        Verdict::NotAllowed,
        "the last check didn't pass"
    );
    assert_eq!(
        cache.get(ARR).unwrap().checked_at,
        setup.start,
        "the last good check"
    );
}

#[tokio::test]
async fn while_esi_is_down_an_entry_24_hours_old_is_unverifiable() {
    let setup = Setup::new().await;
    setup.sso.set_affiliation(ARR, CORP, None);
    let mut cache = setup.cache();
    setup
        .check_at(&mut cache, &corp_policy(), &[ARR], mins(0))
        .await;
    setup.sso.set_public_down(true);

    let verdicts = setup
        .check_at(&mut cache, &corp_policy(), &[ARR], AFFILIATION_GRACE)
        .await;

    assert_eq!(verdicts[&ARR], Verdict::Unverifiable);
}

#[tokio::test]
async fn while_esi_is_down_a_never_verified_character_is_unverifiable() {
    let setup = Setup::new().await;
    setup.sso.set_affiliation(ARR, CORP, None);
    setup.sso.set_public_down(true);
    let mut cache = setup.cache();

    let checked = cache
        .check(&setup.esi, &corp_policy(), &[ARR], setup.start)
        .await
        .unwrap();

    assert_eq!(
        checked[&ARR],
        Checked {
            verdict: Verdict::Unverifiable,
            affiliation: None,
            in_grace: false,
        }
    );
}

#[tokio::test]
async fn a_character_esi_calls_invalid_is_not_allowed_and_the_rest_are_checked() {
    let setup = Setup::new().await;
    setup.sso.set_affiliation(ARR, CORP, None);
    // BEE is unknown to ESI: the batch is a 400, then each is asked alone.
    let mut cache = setup.cache();

    let verdicts = setup
        .check_at(&mut cache, &corp_policy(), &[ARR, BEE], mins(0))
        .await;

    assert_eq!(
        verdicts,
        BTreeMap::from([(ARR, Verdict::Passes), (BEE, Verdict::NotAllowed)])
    );
    assert_eq!(setup.lookups(), vec![vec![BEE, ARR], vec![BEE], vec![ARR]]);
    assert_eq!(cache.get(BEE), None);
}

#[tokio::test]
async fn the_cache_survives_a_restart() {
    let setup = Setup::new().await;
    setup.sso.set_affiliation(ARR, CORP, None);
    setup
        .check_at(&mut setup.cache(), &corp_policy(), &[ARR], mins(0))
        .await;
    setup.sso.set_public_down(true);

    let mut reopened = setup.cache();
    let fresh = setup
        .check_at(&mut reopened, &corp_policy(), &[ARR], mins(30))
        .await;
    let in_grace = setup
        .check_at(&mut reopened, &corp_policy(), &[ARR], hours(5))
        .await;

    assert_eq!(fresh[&ARR], Verdict::Passes);
    assert_eq!(in_grace[&ARR], Verdict::Passes);
    assert_eq!(reopened.get(ARR).unwrap().checked_at, setup.start);
    assert_eq!(
        setup.lookups().len(),
        2,
        "fresh after the restart, then ESI was tried once more at 5 h"
    );
}

/// A lookup that answers with a fixed `Expires`.
struct ExpiresIn(Duration);

impl AffiliationLookup for ExpiresIn {
    fn look_up<'a>(
        &'a self,
        character_ids: &'a [u64],
        now: SystemTime,
    ) -> BoxFuture<'a, Result<LookedUp, LookupUnreachable>> {
        Box::pin(async move {
            Ok(LookedUp {
                found: character_ids
                    .iter()
                    .map(|id| CharacterAffiliation {
                        character_id: *id,
                        corporation_id: CORP,
                        alliance_id: None,
                    })
                    .collect(),
                invalid: vec![],
                expires: Some(now + self.0),
            })
        })
    }
}

#[tokio::test]
async fn an_entry_stays_fresh_until_esi_s_expires_if_that_is_later() {
    let dir = tempfile::tempdir().unwrap();
    let mut cache = AffiliationCache::open(dir.path()).unwrap();
    let now = UNIX_EPOCH + Duration::from_secs(1_800_000_000);

    cache
        .check(&ExpiresIn(hours(2)), &corp_policy(), &[ARR], now)
        .await
        .unwrap();
    cache
        .check(&ExpiresIn(mins(5)), &corp_policy(), &[BEE], now)
        .await
        .unwrap();

    assert_eq!(cache.get(ARR).unwrap().fresh_until, now + hours(2));
    assert_eq!(
        cache.get(BEE).unwrap().fresh_until,
        now + AFFILIATION_FRESH_FOR
    );
    assert!(cache.is_fresh(ARR, now + mins(90)));
    assert!(!cache.is_fresh(BEE, now + mins(90)));
}

/// A gated map's member checks characters through its own cache, so a later
/// check made while ESI is down rests on the earlier one.
#[tokio::test]
async fn a_gated_map_checks_characters_through_its_own_cache() {
    let setup = Setup::new().await;
    setup.sso.set_affiliation(ARR, CORP, None);
    setup.sso.set_affiliation(BEE, OTHER_CORP, None);
    let data = tempfile::tempdir().unwrap();
    let installation = Installation::open(data.path(), Offline).await.unwrap();
    let member = installation
        .create_gated_map_for(
            polarized_runtime::MapName::new("Chain".to_owned()).unwrap(),
            corp_policy(),
            &[],
        )
        .await
        .unwrap();

    let first = member
        .check_affiliations(&setup.esi, &[ARR, BEE], setup.start)
        .await
        .unwrap()
        .unwrap();
    setup.sso.set_public_down(true);
    let later = member
        .check_affiliations(&setup.esi, &[ARR], setup.start + hours(5))
        .await
        .unwrap()
        .unwrap();

    assert_eq!(first[&ARR].verdict, Verdict::Passes);
    assert_eq!(first[&BEE].verdict, Verdict::NotAllowed);
    assert_eq!(later[&ARR].verdict, Verdict::Passes);
    assert!(later[&ARR].in_grace, "ESI was down: the 5 h old check");
    assert_eq!(setup.lookups().len(), 2);
}

#[tokio::test]
async fn an_ungated_map_has_no_affiliations_to_check() {
    let setup = Setup::new().await;
    let data = tempfile::tempdir().unwrap();
    let installation = Installation::open(data.path(), Offline).await.unwrap();
    let member = installation
        .create_map(polarized_runtime::MapName::new("Chain".to_owned()).unwrap())
        .await
        .unwrap();

    let checked = member
        .check_affiliations(&setup.esi, &[ARR], setup.start)
        .await
        .unwrap();

    assert_eq!(checked, None);
    assert!(setup.lookups().is_empty());
}

/// A lookup that answers for some characters and leaves the rest out of
/// both `found` and `invalid`.
struct Partial(Vec<CharacterAffiliation>);

impl AffiliationLookup for Partial {
    fn look_up<'a>(
        &'a self,
        _character_ids: &'a [u64],
        _now: SystemTime,
    ) -> BoxFuture<'a, Result<LookedUp, LookupUnreachable>> {
        Box::pin(async move {
            Ok(LookedUp {
                found: self.0.clone(),
                invalid: vec![],
                expires: None,
            })
        })
    }
}

#[tokio::test]
async fn a_character_missing_from_esi_s_answer_is_judged_as_if_esi_were_down() {
    let setup = Setup::new().await;
    setup.sso.set_affiliation(ARR, CORP, None);
    setup.sso.set_affiliation(BEE, CORP, None);
    let mut cache = setup.cache();
    setup
        .check_at(&mut cache, &corp_policy(), &[ARR, BEE], mins(0))
        .await;
    let only_cee = Partial(vec![CharacterAffiliation {
        character_id: CEE,
        corporation_id: CORP,
        alliance_id: None,
    }]);

    let recent = cache
        .check(
            &only_cee,
            &corp_policy(),
            &[ARR, CEE],
            setup.start + hours(2),
        )
        .await
        .unwrap();
    let old = cache
        .check(
            &only_cee,
            &corp_policy(),
            &[BEE, CEE],
            setup.start + AFFILIATION_GRACE,
        )
        .await
        .unwrap();

    assert_eq!(recent[&ARR].verdict, Verdict::Passes, "a check 2 h old");
    assert!(recent[&ARR].in_grace, "it rests on the old check");
    assert_eq!(recent[&CEE].verdict, Verdict::Passes);
    assert!(!recent[&CEE].in_grace);
    assert_eq!(old[&BEE].verdict, Verdict::Unverifiable, "a check 24 h old");
}
