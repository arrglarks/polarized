//! When ESI takes over from a character's Local chat log, and when the log
//! becomes the jump source again (section 4 of #541). S, X and rule numbers
//! are those of #541.
//!
//! Unless a test says otherwise, Arr's log is the jump source, it was in A
//! when Polarized began to follow it, and ESI last said A, undocked.

use polarized_core::SystemId;
use polarized_esi::LocationAnswer;
use polarized_eve_logs::{EsiReason, JumpSource, Outcome, Place, Source};

use crate::common::{
    A, B, C, K, already_logged, answer, arr_in_a, at, docked, esi_jump, held, in_space, jumped,
    log, logged, logged_in, ship, wait, was_a_jump, was_a_respawn,
};

const ABYSSAL: SystemId = SystemId(32000001);
const D: SystemId = SystemId(31000200);
const CAPSULE: u32 = 670;

/// ESI's answer, asked at `secs`, that Arr is undocked in `system`, with
/// which nothing happens yet.
fn esi_says(arr: &mut JumpSource, secs: u64, system: SystemId) {
    assert_eq!(answer(arr, secs, in_space(secs, system)), vec![]);
}

/// ESI sees Arr undocked in `to` at `secs`, without a gap since it was in
/// `from`.
fn esi_sees(arr: &mut JumpSource, secs: u64, from: SystemId, to: SystemId) -> Vec<Outcome> {
    let mut heard = answer(arr, secs, in_space(secs, to));
    heard.extend(arr.hear(esi_jump(secs, from, to, false), at(secs)));
    heard
}

/// S51 (C2, H7): the log says B, and ESI keeps saying A.
#[test]
fn esi_takes_over_once_it_has_contradicted_a_logged_change_for_30_s() {
    let mut arr = arr_in_a();
    assert_eq!(log(&mut arr, 10, B), vec![jumped(A, B, 10)]);
    for secs in [15, 20, 25, 30, 35] {
        esi_says(&mut arr, secs, A);
    }
    assert_eq!(wait(&mut arr, 39), vec![]);
    assert_eq!((arr.location(), arr.source()), (Some(B), Source::Log));

    assert_eq!(wait(&mut arr, 40), vec![], "no jump, and none taken back");
    assert_eq!(arr.location(), Some(A));
    assert_eq!(arr.source(), Source::Esi(EsiReason::Mismatch));

    // S52: ESI was only slow.
    assert_eq!(esi_sees(&mut arr, 50, A, B), vec![jumped(A, B, 50)]);
    assert_eq!(arr.location(), Some(B));
}

/// S44 with C2: what ESI said before the last 10 s of the 30 is late (C1),
/// and says nothing about the log.
#[test]
fn esi_does_not_take_over_while_it_is_silent() {
    let mut arr = arr_in_a();
    log(&mut arr, 10, B);
    esi_says(&mut arr, 29, A);
    wait(&mut arr, 40);
    wait(&mut arr, 100);
    assert_eq!((arr.location(), arr.source()), (Some(B), Source::Log));

    // It still says A when it is back.
    esi_says(&mut arr, 101, A);
    wait(&mut arr, 102);
    assert_eq!(arr.location(), Some(A));
    assert_eq!(arr.source(), Source::Esi(EsiReason::Mismatch));
}

/// S53 (C2, J2): the log is from a session that has ended, so Arr has no
/// current one here.
#[test]
fn esi_takes_over_from_an_old_log_that_it_contradicts_for_30_s() {
    let mut arr = JumpSource::default();
    arr.hear(already_logged(0, Place::System(B)), at(0));
    for secs in [0, 5, 10, 15, 20, 25] {
        esi_says(&mut arr, secs, A);
    }
    assert_eq!(wait(&mut arr, 29), vec![]);
    assert_eq!(arr.source(), Source::Log);
    assert_eq!(wait(&mut arr, 30), vec![]);
    assert_eq!(arr.source(), Source::Esi(EsiReason::NoLog));
    assert_eq!(arr.location(), Some(A));
}

/// S54 (C3): accepted that this is 10 s later than without a log (X7).
#[test]
fn a_jump_the_log_misses_is_mapped_10_s_after_esi_saw_it() {
    let mut arr = arr_in_a();
    assert_eq!(esi_sees(&mut arr, 10, A, B), vec![]);
    assert_eq!(wait(&mut arr, 19), vec![]);
    assert_eq!((arr.location(), arr.source()), (Some(A), Source::Log));

    assert_eq!(wait(&mut arr, 20), vec![jumped(A, B, 10)]);
    assert_eq!(arr.location(), Some(B));
    assert_eq!(arr.source(), Source::Esi(EsiReason::NoLog), "no new line");
    assert_eq!(wait(&mut arr, 60), vec![], "once");
    assert_eq!(esi_sees(&mut arr, 65, B, C), vec![jumped(B, C, 65)]);
}

/// S54: the reason shown for a log that did name systems before (N3).
#[test]
fn a_current_log_that_missed_a_jump_is_the_reason() {
    let mut arr = arr_in_a();
    log(&mut arr, 10, B);
    assert_eq!(esi_sees(&mut arr, 15, A, B), vec![], "the log's jump");
    assert_eq!(esi_sees(&mut arr, 60, B, C), vec![]);
    assert_eq!(wait(&mut arr, 69), vec![]);
    assert_eq!(wait(&mut arr, 70), vec![jumped(B, C, 60)]);
    assert_eq!(arr.source(), Source::Esi(EsiReason::MissedJump));
}

/// S110 (X11): the file is old, but ends where Arr is parked. Its first jump
/// on another computer is mapped 10 s late: accepted.
#[test]
fn an_old_log_that_ends_where_the_character_is_costs_10_s_once() {
    let mut arr = JumpSource::default();
    arr.hear(already_logged(0, Place::System(A)), at(1000));
    esi_says(&mut arr, 1000, A);
    wait(&mut arr, 1100);
    assert_eq!(arr.source(), Source::Log);

    assert_eq!(esi_sees(&mut arr, 1200, A, B), vec![]);
    assert_eq!(wait(&mut arr, 1209), vec![]);
    assert_eq!(wait(&mut arr, 1210), vec![jumped(A, B, 1200)]);
    assert_eq!(arr.source(), Source::Esi(EsiReason::NoLog));
}

/// S55 (C3): the log names it in time, so it is the log's jump.
#[test]
fn a_jump_the_log_names_within_10_s_is_mapped_once() {
    let mut arr = arr_in_a();
    assert_eq!(esi_sees(&mut arr, 10, A, B), vec![]);
    assert_eq!(log(&mut arr, 19, B), vec![jumped(A, B, 19)]);
    assert_eq!(wait(&mut arr, 20), vec![]);
    assert_eq!(wait(&mut arr, 100), vec![]);
    assert_eq!((arr.location(), arr.source()), (Some(B), Source::Log));
}

/// S48 with C3: ESI settles a docked arrival itself, some seconds after it
/// saw it. By then the log has reported the change.
#[test]
fn a_docked_arrival_that_the_log_names_is_told_once() {
    let mut arr = arr_in_a();
    assert_eq!(answer(&mut arr, 10, docked(10, K)), vec![]);
    assert_eq!(log(&mut arr, 12, K), vec![held(A, K)]);

    let in_a_capsule = LocationAnswer {
        ship: ship(15, CAPSULE),
        ..docked(10, K)
    };
    let heard = answer(&mut arr, 15, in_a_capsule);
    assert_eq!(heard, vec![was_a_respawn(A, K)]);
    assert_eq!(arr.hear(esi_jump(10, A, K, true), at(15)), vec![]);
}

/// S56 (C3): after a gap in polling ESI doesn't know how Arr got there.
#[test]
fn a_change_the_log_misses_is_no_jump_if_esi_had_a_gap() {
    let mut arr = arr_in_a();
    esi_says(&mut arr, 300, B);
    assert_eq!(wait(&mut arr, 309), vec![]);
    assert_eq!((arr.location(), arr.source()), (Some(A), Source::Log));

    assert_eq!(wait(&mut arr, 310), vec![]);
    assert_eq!(arr.location(), Some(B));
    assert_eq!(arr.source(), Source::Esi(EsiReason::NoLog));
}

/// C3: a pod death that the log missed is a respawn, as ESI says.
#[test]
fn a_respawn_the_log_misses_is_a_respawn() {
    let mut arr = arr_in_a();
    let in_a_capsule = LocationAnswer {
        ship: ship(10, CAPSULE),
        ..docked(10, K)
    };
    answer(&mut arr, 10, in_a_capsule);
    assert_eq!(arr.hear(esi_jump(10, A, K, true), at(10)), vec![]);
    assert_eq!(wait(&mut arr, 20), vec![Outcome::Respawned { to: K }]);
}

/// S57 (C3): the log missed B, and has gone on from there.
#[test]
fn a_log_that_names_a_later_system_leaves_the_jump_before_to_esi() {
    let mut arr = arr_in_a();
    assert_eq!(esi_sees(&mut arr, 10, A, B), vec![]);
    assert_eq!(
        log(&mut arr, 15, C),
        vec![jumped(A, B, 10), jumped(B, C, 15)]
    );
    assert_eq!(esi_sees(&mut arr, 18, B, C), vec![], "the log's jump");
    assert_eq!(wait(&mut arr, 100), vec![]);
    assert_eq!((arr.location(), arr.source()), (Some(C), Source::Log));
}

/// S57, H6: as above, but the jump that ESI saw follows a held one, and its
/// ship is still being asked for.
#[test]
fn a_jump_only_esi_saw_comes_between_the_logs_even_if_esi_settles_it_later() {
    let mut arr = arr_in_a();
    assert_eq!(log(&mut arr, 0, K), vec![held(A, K)]);
    assert_eq!(answer(&mut arr, 10, docked(10, K)), vec![]);
    assert_eq!(esi_sees(&mut arr, 20, K, B), vec![]);
    assert_eq!(
        log(&mut arr, 25, C),
        vec![was_a_jump(A, K, 0), jumped(K, B, 20), jumped(B, C, 25)]
    );

    let mut arr = arr_in_a();
    assert_eq!(answer(&mut arr, 10, docked(10, K)), vec![]);
    assert_eq!(log(&mut arr, 13, B), vec![jumped(K, B, 13)]);
    let heard = arr.hear(esi_jump(10, A, K, false), at(15));
    assert_eq!(heard, vec![jumped(A, K, 10)]);
}

/// C3: ESI is two jumps ahead, and the log names only the first in time.
#[test]
fn each_jump_that_esi_sees_gives_the_log_10_s() {
    let mut arr = arr_in_a();
    assert_eq!(esi_sees(&mut arr, 10, A, B), vec![]);
    assert_eq!(esi_sees(&mut arr, 15, B, C), vec![]);
    assert_eq!(log(&mut arr, 18, B), vec![jumped(A, B, 18)]);
    assert_eq!(wait(&mut arr, 24), vec![]);
    assert_eq!(wait(&mut arr, 25), vec![jumped(B, C, 15)]);
    assert_eq!(arr.location(), Some(C));

    // Or neither.
    let mut arr = arr_in_a();
    assert_eq!(esi_sees(&mut arr, 10, A, B), vec![]);
    assert_eq!(esi_sees(&mut arr, 15, B, C), vec![]);
    let both = vec![jumped(A, B, 10), jumped(B, C, 15)];
    assert_eq!(wait(&mut arr, 20), both);
    assert_eq!(arr.location(), Some(C));
}

/// C1, C3: ESI was behind when it saw a jump that the log missed. Arr was in
/// B by then, so that jump didn't start where ESI last saw it.
#[test]
fn a_missed_jump_starts_where_the_log_last_had_the_character() {
    let mut arr = arr_in_a();
    assert_eq!(log(&mut arr, 10, B), vec![jumped(A, B, 10)]);
    assert_eq!(esi_sees(&mut arr, 25, A, C), vec![]);
    assert_eq!(wait(&mut arr, 34), vec![]);
    assert_eq!(wait(&mut arr, 35), vec![jumped(B, C, 25)]);
}

/// C3: the log missed B, and names C before ESI has seen either. ESI then
/// agrees with it, so it stays the source.
#[test]
fn esi_catching_up_by_another_way_agrees_with_the_log() {
    let mut arr = arr_in_a();
    assert_eq!(log(&mut arr, 10, C), vec![jumped(A, C, 10)]);
    assert_eq!(esi_sees(&mut arr, 12, A, B), vec![]);
    assert_eq!(
        esi_sees(&mut arr, 17, B, C),
        vec![jumped(A, B, 12), jumped(B, C, 17)]
    );
    assert_eq!(wait(&mut arr, 100), vec![]);
    assert_eq!((arr.location(), arr.source()), (Some(C), Source::Log));
}

/// C1, C3: after a jump there and back that ESI has seen, naming the other
/// system again is a new jump. While it may not have seen it, it is late.
#[test]
fn a_jump_missed_after_one_there_and_back_is_noticed() {
    for esi_saw_it in [true, false] {
        let mut arr = arr_in_a();
        log(&mut arr, 0, B);
        log(&mut arr, 10, A);
        if esi_saw_it {
            assert_eq!(esi_sees(&mut arr, 12, A, B), vec![]);
            assert_eq!(esi_sees(&mut arr, 17, B, A), vec![]);
        } else {
            esi_says(&mut arr, 12, A);
        }
        // Long enough for ESI to have caught up.
        esi_says(&mut arr, 40, A);
        assert_eq!(esi_sees(&mut arr, 45, A, B), vec![]);
        assert_eq!(wait(&mut arr, 54), vec![]);
        assert_eq!(wait(&mut arr, 55), vec![jumped(A, B, 45)]);
    }
}

/// S75 (X8, J2): the client crashes while Arr jumps, and starts again in B.
/// The new file reports no jump, so ESI's counts, whenever it sees it. If
/// ESI had a gap the jump isn't mapped: accepted.
#[test]
fn a_new_file_leaves_a_jump_to_where_it_starts_to_esi() {
    let mut arr = arr_in_a();
    assert_eq!(esi_sees(&mut arr, 10, A, B), vec![]);
    let heard = arr.hear(logged_in(15, Place::System(B)), at(15));
    assert_eq!(heard, vec![jumped(A, B, 10)]);
    assert_eq!(wait(&mut arr, 100), vec![]);
    assert_eq!((arr.location(), arr.source()), (Some(B), Source::Log));

    let mut arr = arr_in_a();
    assert_eq!(arr.hear(logged_in(15, Place::System(B)), at(15)), vec![]);
    assert_eq!(esi_sees(&mut arr, 17, A, B), vec![jumped(A, B, 17)]);

    let mut arr = arr_in_a();
    esi_says(&mut arr, 10, B);
    assert_eq!(arr.hear(logged_in(15, Place::System(B)), at(15)), vec![]);
    assert_eq!(wait(&mut arr, 100), vec![]);
    assert_eq!((arr.location(), arr.source()), (Some(B), Source::Log));
}

/// J2, C1: a new file changes nothing about a jump the old one named.
#[test]
fn a_new_file_does_not_get_a_logged_jump_mapped_twice() {
    let mut arr = arr_in_a();
    assert_eq!(log(&mut arr, 10, B), vec![jumped(A, B, 10)]);
    arr.hear(logged_in(12, Place::System(B)), at(12));
    assert_eq!(esi_sees(&mut arr, 15, A, B), vec![]);
}

/// S31 (J4): the log says "Unknown" in Abyssal deadspace.
#[test]
fn esi_naming_an_abyssal_system_is_no_disagreement() {
    let mut arr = arr_in_a();
    arr.hear(logged(10, Place::Unknown), at(10));
    for secs in (12..=72).step_by(5) {
        assert_eq!(esi_sees(&mut arr, secs, A, ABYSSAL), vec![]);
        assert_eq!((arr.location(), arr.source()), (Some(A), Source::Log));
    }

    // Arr leaves it where it entered.
    assert_eq!(esi_sees(&mut arr, 77, ABYSSAL, A), vec![]);
    assert_eq!(log(&mut arr, 78, A), vec![]);
    assert_eq!(wait(&mut arr, 200), vec![]);
    assert_eq!((arr.location(), arr.source()), (Some(A), Source::Log));
}

/// J4 with C3: Arr died in there, and the log is stuck. It didn't get to K
/// from where it entered.
#[test]
fn a_change_from_an_abyssal_system_never_starts_elsewhere() {
    let mut arr = arr_in_a();
    log(&mut arr, 0, B);
    arr.hear(logged(10, Place::Unknown), at(10));
    esi_says(&mut arr, 15, ABYSSAL);
    assert_eq!(esi_sees(&mut arr, 20, ABYSSAL, D), vec![]);
    assert_eq!(wait(&mut arr, 30), vec![jumped(ABYSSAL, D, 20)]);
}
