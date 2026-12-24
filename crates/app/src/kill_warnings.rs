//! **Kill warnings** (spec #382 §8.3–8.5): which kills warn of danger near
//! this installation's characters, which systems alert, and what dismissing
//! a system's notice does. A state machine of its own: the time and what is
//! near are passed in, and it neither shows nor plays anything.
//!
//! What it keeps is about the installation, not one map: a kill that warned
//! on one map doesn't warn again on the next, and a system dismissed on one
//! stays so on the other. It is in memory only, so a restart can repeat a
//! warning (§8.7).

use std::collections::{BTreeMap, HashMap};
use std::time::Duration;

use polarized_runtime::{Kill, KillmailId, MapState, RECENT_KILL, SystemId, Timestamp, jumps_from};

/// How old a kill can be, by its own time, and still warn.
const WARNS_FOR: Duration = Duration::from_secs(15 * 60);

/// How long no kill may have warned in a system for the next one to alert
/// again, however far it is.
const QUIET: Duration = Duration::from_secs(15 * 60);

/// The nearest character to a system.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Nearest {
    pub jumps: u32,
    /// Its ID.
    pub character: u64,
}

/// A system in range with kills that warn now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Nearby {
    pub system: SystemId,
    pub nearest: Nearest,
    /// The kills that warn, the latest first: at least one.
    pub kills: Vec<Kill>,
}

/// The systems at most `range` jumps away from any of `characters`, given
/// as their ID and system, each with the nearest one. Of several as near,
/// that is the first.
pub(crate) fn in_range(
    state: &MapState,
    characters: impl IntoIterator<Item = (u64, SystemId)>,
    range: u32,
) -> BTreeMap<SystemId, Nearest> {
    let mut systems: BTreeMap<SystemId, Nearest> = BTreeMap::new();
    for (character, at) in characters {
        for (system, jumps) in jumps_from(state, at) {
            if jumps <= range && systems.get(&system).is_none_or(|n| jumps < n.jumps) {
                systems.insert(system, Nearest { jumps, character });
            }
        }
    }
    systems
}

/// The systems `in_range` where one of `kills` warns at `now`, the nearest
/// first.
pub(crate) fn nearby<'a>(
    in_range: &BTreeMap<SystemId, Nearest>,
    kills: impl IntoIterator<Item = &'a Kill>,
    now: Timestamp,
) -> Vec<Nearby> {
    let mut systems: BTreeMap<SystemId, Nearby> = BTreeMap::new();
    for kill in kills {
        let Some(&nearest) = in_range.get(&kill.system) else {
            continue;
        };
        if kill.npc_only || since(kill.killed_at, now) > WARNS_FOR {
            continue;
        }
        let nearby = systems.entry(kill.system).or_insert(Nearby {
            system: kill.system,
            nearest,
            kills: Vec::new(),
        });
        nearby.kills.push(*kill);
    }
    let mut systems: Vec<Nearby> = systems.into_values().collect();
    for nearby in &mut systems {
        nearby.kills.sort_by_key(|k| std::cmp::Reverse(k.killed_at));
    }
    // As near, they stay in one order while kills come in.
    systems.sort_by_key(|nearby| (nearby.nearest.jumps, nearby.system));
    systems
}

/// What has warned and alerted so far.
#[derive(Debug, Default)]
pub(crate) struct KillWarnings {
    /// When each kill warned: each does once.
    warned: HashMap<KillmailId, Timestamp>,
    systems: BTreeMap<SystemId, Alerted>,
}

/// What the kills in one system have done.
#[derive(Debug)]
struct Alerted {
    /// How far the nearest character was when it last alerted.
    jumps: u32,
    /// When a kill last warned here, alerting or not.
    warned_at: Timestamp,
    /// Its notice was dismissed, and it hasn't alerted since.
    dismissed: bool,
}

impl KillWarnings {
    /// Takes in what is `nearby` at `now`, and gives the systems that alert
    /// now, in the same order: those with a kill that warns for the first
    /// time, if none has warned there yet, or for 15 minutes, or if it is
    /// closer than when the system last alerted.
    pub(crate) fn update(&mut self, nearby: &[Nearby], now: Timestamp) -> Vec<SystemId> {
        // A kill is long gone by then, and a system would alert anyway.
        self.warned
            .retain(|_, warned_at| since(*warned_at, now) <= RECENT_KILL);
        self.systems
            .retain(|_, system| since(system.warned_at, now) <= RECENT_KILL);
        let mut alerting = Vec::new();
        for Nearby {
            system,
            nearest,
            kills,
        } in nearby
        {
            let before = self.warned.len();
            for kill in kills {
                self.warned.entry(kill.id).or_insert(now);
            }
            if self.warned.len() == before {
                continue;
            }
            let quietly = self.systems.get_mut(system).filter(|before| {
                since(before.warned_at, now) < QUIET && nearest.jumps >= before.jumps
            });
            if let Some(before) = quietly {
                before.warned_at = now;
                continue;
            }
            let alerted = Alerted {
                jumps: nearest.jumps,
                warned_at: now,
                dismissed: false,
            };
            self.systems.insert(*system, alerted);
            alerting.push(*system);
        }
        alerting
    }

    /// The user dismissed `system`'s notice: it stays away until the system
    /// alerts again.
    pub(crate) fn dismiss(&mut self, system: SystemId) {
        if let Some(system) = self.systems.get_mut(&system) {
            system.dismissed = true;
        }
    }

    /// Whether `system`'s notice was dismissed.
    pub(crate) fn is_dismissed(&self, system: SystemId) -> bool {
        self.systems.get(&system).is_some_and(|s| s.dismissed)
    }
}

/// How long ago `at` was at `now`: nothing if it is still to come.
fn since(at: Timestamp, now: Timestamp) -> Duration {
    let millis = now.0.saturating_sub(at.0);
    Duration::from_millis(u64::try_from(millis).unwrap_or(0))
}

#[cfg(test)]
mod tests {
    //! The rules of §8.3–8.5, a second at a time where it matters. What is
    //! in range is worked out from a map in `in_range`'s own tests, and
    //! given as jumps in the others.

    use super::*;

    const X: SystemId = SystemId(31000001);
    const Y: SystemId = SystemId(31000002);
    const Z: SystemId = SystemId(31000003);
    const ARR: u64 = 1;
    const BEE: u64 = 2;

    const SECOND: i64 = 1000;
    const MINUTE: i64 = 60 * SECOND;

    /// What the machine is given, and what it made of it.
    struct Scene {
        warnings: KillWarnings,
        kills: Vec<Kill>,
        in_range: BTreeMap<SystemId, Nearest>,
        now: Timestamp,
    }

    impl Scene {
        fn new() -> Self {
            Self {
                warnings: KillWarnings::default(),
                kills: Vec::new(),
                in_range: BTreeMap::new(),
                now: Timestamp(1_800_000_000_000),
            }
        }

        /// Arr is now this far from each system, and out of range of the
        /// others.
        fn arr_is(&mut self, jumps: &[(SystemId, u32)]) {
            let nearest = |&(system, jumps)| {
                let character = ARR;
                (system, Nearest { jumps, character })
            };
            self.in_range = jumps.iter().map(nearest).collect();
        }

        /// A kill in `system` that happened `ago` arrives.
        fn kill(&mut self, system: SystemId, ago: i64) {
            self.kills.push(Kill {
                id: KillmailId(self.kills.len() as u64 + 1),
                system,
                killed_at: Timestamp(self.now.0 - ago),
                ship_type: 587,
                npc_only: false,
                isk: None,
            });
        }

        fn nearby(&self) -> Vec<Nearby> {
            nearby(&self.in_range, &self.kills, self.now)
        }

        /// Takes in what is so now, and gives the systems that alert.
        fn alerts(&mut self) -> Vec<SystemId> {
            let nearby = self.nearby();
            self.warnings.update(&nearby, self.now)
        }

        /// `time` passes, with a look at what is so every second. Gives the
        /// systems that alerted.
        fn pass(&mut self, time: i64) -> Vec<SystemId> {
            let mut alerted = Vec::new();
            for _ in 0..time / SECOND {
                self.now.0 += SECOND;
                alerted.extend(self.alerts());
            }
            alerted
        }

        /// The notices: each system with its jumps and number of kills.
        fn notices(&self) -> Vec<(SystemId, u32, usize)> {
            (self.nearby().iter())
                .filter(|n| !self.warnings.is_dismissed(n.system))
                .map(|n| (n.system, n.nearest.jumps, n.kills.len()))
                .collect()
        }
    }

    const NONE: [SystemId; 0] = [];

    #[test]
    fn the_first_kill_alerts_and_later_ones_only_update_the_notice() {
        let mut scene = Scene::new();
        scene.arr_is(&[(X, 2)]);
        assert_eq!(scene.alerts(), NONE);
        scene.kill(X, 0);
        assert_eq!(scene.alerts(), [X]);
        assert_eq!(scene.notices(), [(X, 2, 1)]);
        assert_eq!(scene.pass(5 * MINUTE), NONE, "a kill warns once");

        scene.kill(X, 0);
        scene.kill(X, MINUTE);
        assert_eq!(scene.alerts(), NONE);
        assert_eq!(scene.notices(), [(X, 2, 3)]);
    }

    #[test]
    fn a_notice_lasts_until_its_newest_kill_is_over_15_minutes_old() {
        let mut scene = Scene::new();
        scene.arr_is(&[(X, 1)]);
        scene.kill(X, 10 * MINUTE);
        scene.kill(X, 0);
        scene.alerts();
        assert_eq!(scene.notices(), [(X, 1, 2)]);

        scene.pass(5 * MINUTE + SECOND);
        assert_eq!(scene.notices(), [(X, 1, 1)], "the older one is over");
        scene.pass(10 * MINUTE - SECOND);
        assert_eq!(scene.notices(), [(X, 1, 1)]);
        scene.pass(SECOND);
        assert_eq!(scene.notices(), []);
    }

    #[test]
    fn a_kill_that_arrives_late_warns_if_it_is_young_enough_by_its_own_time() {
        let mut scene = Scene::new();
        scene.arr_is(&[(X, 0), (Y, 0)]);
        scene.kill(X, 15 * MINUTE + SECOND);
        scene.kill(Y, 15 * MINUTE);
        assert_eq!(scene.alerts(), [Y]);
        assert_eq!(scene.notices(), [(Y, 0, 1)]);
        scene.pass(SECOND);
        assert_eq!(scene.notices(), []);
    }

    #[test]
    fn a_kill_only_npcs_did_never_warns() {
        let mut scene = Scene::new();
        scene.arr_is(&[(X, 0)]);
        scene.kill(X, 0);
        scene.kills[0].npc_only = true;
        assert_eq!(scene.pass(MINUTE), NONE);
        assert_eq!(scene.notices(), []);
    }

    #[test]
    fn the_latest_kill_is_first_in_whatever_order_they_came() {
        let mut scene = Scene::new();
        scene.arr_is(&[(X, 0)]);
        for ago in [3, 1, 2] {
            scene.kill(X, ago * MINUTE);
        }
        let ids: Vec<u64> = scene.nearby()[0].kills.iter().map(|k| k.id.0).collect();
        assert_eq!(ids, [2, 3, 1]);
    }

    #[test]
    fn after_15_minutes_without_a_warning_a_new_kill_alerts_again() {
        let mut scene = Scene::new();
        scene.arr_is(&[(X, 2)]);
        scene.kill(X, 0);
        assert_eq!(scene.alerts(), [X]);
        scene.pass(10 * MINUTE);
        scene.kill(X, 0);
        assert_eq!(scene.alerts(), NONE);

        // Each kill starts the 15 minutes anew, as does a silent one.
        scene.pass(15 * MINUTE - SECOND);
        scene.kill(X, 0);
        assert_eq!(scene.alerts(), NONE);
        scene.pass(15 * MINUTE);
        scene.kill(X, 0);
        assert_eq!(scene.alerts(), [X]);
    }

    #[test]
    fn a_new_kill_closer_than_at_the_last_alert_alerts_again() {
        let mut scene = Scene::new();
        scene.arr_is(&[(X, 2)]);
        scene.kill(X, 0);
        assert_eq!(scene.alerts(), [X]);

        // Closer, but nothing new happened there.
        scene.arr_is(&[(X, 1)]);
        assert_eq!(scene.pass(MINUTE), NONE);
        scene.kill(X, 0);
        assert_eq!(scene.alerts(), [X]);
        // As close as then, and then further away.
        scene.kill(X, 0);
        assert_eq!(scene.alerts(), NONE);
        scene.arr_is(&[(X, 3)]);
        scene.kill(X, 0);
        assert_eq!(scene.alerts(), NONE);
        // Closer than just before, but not than when it alerted.
        scene.arr_is(&[(X, 1)]);
        scene.kill(X, 0);
        assert_eq!(scene.alerts(), NONE);
        assert_eq!(scene.notices(), [(X, 1, 5)]);
    }

    #[test]
    fn out_of_range_and_back_a_notice_returns_without_another_alert() {
        let mut scene = Scene::new();
        scene.arr_is(&[(X, 2)]);
        scene.kill(X, 0);
        assert_eq!(scene.alerts(), [X]);
        scene.arr_is(&[]);
        assert_eq!(scene.pass(MINUTE), NONE);
        assert_eq!(scene.notices(), []);

        // Even if it is closer now.
        scene.arr_is(&[(X, 1)]);
        assert_eq!(scene.pass(MINUTE), NONE);
        assert_eq!(scene.notices(), [(X, 1, 1)]);

        // What happened meanwhile warns as it comes in range.
        scene.arr_is(&[]);
        scene.kill(X, 0);
        assert_eq!(scene.pass(MINUTE), NONE);
        scene.arr_is(&[(X, 2)]);
        assert_eq!(scene.pass(MINUTE), NONE, "it was at 2 jumps before");
        assert_eq!(scene.notices(), [(X, 2, 2)]);

        // Too late, it doesn't return.
        scene.arr_is(&[]);
        scene.pass(15 * MINUTE);
        scene.arr_is(&[(X, 0)]);
        assert_eq!(scene.pass(MINUTE), NONE);
        assert_eq!(scene.notices(), []);
    }

    #[test]
    fn a_character_that_comes_near_a_young_kill_gets_its_first_warning_then() {
        let mut scene = Scene::new();
        scene.kill(X, 0);
        assert_eq!(scene.pass(14 * MINUTE), NONE);
        scene.arr_is(&[(X, 3)]);
        assert_eq!(scene.pass(SECOND), [X]);
    }

    #[test]
    fn a_dismissed_system_stays_silent_until_it_would_alert_again() {
        let mut scene = Scene::new();
        scene.arr_is(&[(X, 2), (Y, 3)]);
        scene.kill(X, 0);
        scene.kill(Y, 0);
        assert_eq!(scene.alerts(), [X, Y]);
        scene.warnings.dismiss(X);
        assert_eq!(scene.notices(), [(Y, 3, 1)]);

        // Another kill at the same distance, and out of range and back.
        scene.kill(X, 0);
        assert_eq!(scene.pass(MINUTE), NONE);
        scene.arr_is(&[]);
        scene.pass(SECOND);
        scene.arr_is(&[(X, 1)]);
        assert_eq!(scene.pass(SECOND), NONE);
        assert_eq!(scene.notices(), []);

        // A closer one.
        scene.kill(X, 0);
        assert_eq!(scene.alerts(), [X]);
        assert_eq!(scene.notices(), [(X, 1, 3)]);
    }

    #[test]
    fn a_dismissed_system_alerts_again_after_15_quiet_minutes() {
        let mut scene = Scene::new();
        scene.arr_is(&[(X, 2)]);
        scene.kill(X, 0);
        scene.alerts();
        scene.warnings.dismiss(X);
        scene.pass(8 * MINUTE);
        scene.kill(X, 0);
        assert_eq!(scene.pass(8 * MINUTE), NONE);
        scene.kill(X, 0);
        assert_eq!(scene.alerts(), NONE, "8 minutes after the last");
        assert_eq!(scene.notices(), []);

        scene.pass(15 * MINUTE);
        scene.kill(X, 0);
        assert_eq!(scene.alerts(), [X]);
        assert_eq!(scene.notices(), [(X, 2, 2)]);
    }

    #[test]
    fn a_kill_dated_ahead_by_another_members_clock_stays_dismissed() {
        let mut scene = Scene::new();
        scene.arr_is(&[(X, 2)]);
        scene.kill(X, -5 * MINUTE);
        assert_eq!(scene.alerts(), [X]);
        scene.warnings.dismiss(X);
        assert_eq!(scene.pass(20 * MINUTE), NONE);
        assert_eq!(scene.notices(), []);
    }

    #[test]
    fn dismissing_a_system_that_never_warned_doesnt_silence_it() {
        let mut scene = Scene::new();
        scene.warnings.dismiss(X);
        scene.arr_is(&[(X, 2)]);
        scene.kill(X, 0);
        assert_eq!(scene.alerts(), [X]);
        assert_eq!(scene.notices(), [(X, 2, 1)]);
    }

    #[test]
    fn systems_that_warn_together_alert_together_the_nearest_first() {
        let mut scene = Scene::new();
        scene.arr_is(&[(X, 3), (Y, 1), (Z, 1)]);
        for system in [X, Z, Y] {
            scene.kill(system, 0);
        }
        assert_eq!(scene.alerts(), [Y, Z, X]);
        assert_eq!(scene.notices(), [(Y, 1, 1), (Z, 1, 1), (X, 3, 1)]);
        // Only one of them again.
        scene.arr_is(&[(X, 1), (Y, 1), (Z, 3)]);
        for system in [X, Z, Y] {
            scene.kill(system, 0);
        }
        assert_eq!(scene.alerts(), [X]);
        assert_eq!(scene.notices(), [(X, 1, 2), (Y, 1, 2), (Z, 3, 2)]);
    }

    #[test]
    fn with_no_warnings_given_for_a_while_they_return_as_they_were() {
        // The active map is another one, or warnings are switched off: then
        // nothing is near.
        let mut scene = Scene::new();
        scene.arr_is(&[(X, 2), (Y, 2)]);
        scene.kill(X, 0);
        scene.kill(Y, 0);
        assert_eq!(scene.alerts(), [X, Y]);
        scene.warnings.dismiss(Y);
        scene.arr_is(&[]);
        scene.pass(MINUTE);
        assert_eq!(scene.notices(), []);
        scene.kill(X, 0);
        scene.kill(Z, 0);

        scene.arr_is(&[(X, 2), (Y, 2), (Z, 2)]);
        assert_eq!(scene.alerts(), [Z], "only Z had never warned");
        assert_eq!(scene.notices(), [(X, 2, 2), (Z, 2, 1)]);
    }

    #[test]
    fn nothing_is_kept_of_long_ago() {
        let mut scene = Scene::new();
        scene.arr_is(&[(X, 2)]);
        scene.kill(X, 0);
        scene.alerts();
        scene.pass(3 * 60 * MINUTE + SECOND);
        assert!(scene.warnings.warned.is_empty());
        assert!(scene.warnings.systems.is_empty());
    }

    mod in_range {
        //! Which systems are in range, and of whom, on a map.

        use super::*;

        use polarized_core::{ActorId, MapDocument, MapId, MapName};

        /// A - X - Y - Z.
        const A: SystemId = SystemId(31000000);

        fn chain() -> MapState {
            let name = MapName::new("Chain".into()).unwrap();
            let mut map = MapDocument::create(MapId([1; 16]), name, ActorId(vec![1; 16]));
            for system in [A, X, Y, Z] {
                map.add_system(system, Timestamp(0)).unwrap();
            }
            for (a, b) in [(A, X), (X, Y), (Y, Z)] {
                map.add_connection(a, b, Timestamp(0)).unwrap();
            }
            map.state().unwrap()
        }

        fn found(characters: &[(u64, SystemId)], range: u32) -> Vec<(SystemId, u32, u64)> {
            in_range(&chain(), characters.iter().copied(), range)
                .into_iter()
                .map(|(system, n)| (system, n.jumps, n.character))
                .collect()
        }

        #[test]
        fn the_range_is_the_most_jumps_and_0_is_the_own_system() {
            assert_eq!(found(&[(ARR, A)], 0), [(A, 0, ARR)]);
            assert_eq!(
                found(&[(ARR, A)], 2),
                [(A, 0, ARR), (X, 1, ARR), (Y, 2, ARR)]
            );
        }

        #[test]
        fn the_distance_is_from_the_nearest_character() {
            assert_eq!(
                found(&[(ARR, A), (BEE, Z)], 10),
                [(A, 0, ARR), (X, 1, ARR), (Y, 1, BEE), (Z, 0, BEE)]
            );
            // As near: the first one.
            assert_eq!(
                found(&[(BEE, X), (ARR, X)], 1),
                [(A, 1, BEE), (X, 0, BEE), (Y, 1, BEE)]
            );
        }

        #[test]
        fn when_the_nearest_changes_only_a_new_closer_kill_alerts() {
            let mut scene = Scene::new();
            let at = |arr, bee| in_range(&chain(), [(ARR, arr), (BEE, bee)], 3);
            scene.in_range = at(A, SystemId(1));
            scene.kill(Z, 0);
            assert_eq!(scene.alerts(), [Z]);
            assert_eq!(scene.notices(), [(Z, 3, 1)]);

            // Bee comes in nearer than Arr.
            scene.in_range = at(A, Y);
            assert_eq!(scene.alerts(), NONE);
            let nearest = scene.nearby()[0].nearest;
            assert_eq!((nearest.jumps, nearest.character), (1, BEE));
            scene.kill(Z, 0);
            assert_eq!(scene.alerts(), [Z]);

            // Bee leaves again, and Arr is the nearest, further away.
            scene.in_range = at(A, SystemId(1));
            scene.kill(Z, 0);
            assert_eq!(scene.alerts(), NONE);
            let nearest = scene.nearby()[0].nearest;
            assert_eq!((nearest.jumps, nearest.character), (3, ARR));
        }
    }
}
