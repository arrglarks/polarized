//! When ESI takes over from a character's Local chat log, and when the log
//! becomes the jump source again (section 4 of #541). S, X and rule numbers
//! are those of #541.
//!
//! Unless a test says otherwise, Arr's log is the jump source, it was in A
//! when Polarized began to follow it, and ESI last said A, undocked.

use polarized_core::SystemId;
use polarized_esi::LocationAnswer;
use polarized_eve_logs::{EsiReason, Input, JumpSource, LogNews, Outcome, Place, Source};

use crate::common::{
    A, B, C, K, L, already_logged, answer, arr_in_a, at, docked, esi_jump, held, in_space, jumped,
    log, logged, logged_in, ship, wait, was_a_jump, was_a_respawn, was_dropped,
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

/// Lines stamped and naming `lines`, all read at `secs`.
fn read_at_once(arr: &mut JumpSource, secs: u64, lines: &[(u64, Place)]) -> Vec<Outcome> {
    let lines: Vec<_> = (lines.iter())
        .map(|&(stamped, place)| logged(stamped, place))
        .collect();
    arr.hear_all(&lines, at(secs))
}

/// S25, J1: after a sleep ESI answers before the log is read. Its system is
/// the last that the log names, so everything before it comes first.
#[test]
fn a_backlog_is_mapped_in_order_even_if_esi_is_already_at_its_end() {
    let [b, c, k] = [B, C, K].map(Place::System);
    let mut arr = arr_in_a();
    esi_says(&mut arr, 3600, C);
    assert_eq!(
        read_at_once(&mut arr, 3600, &[(60, b), (120, c)]),
        vec![jumped(A, B, 60), jumped(B, C, 120)]
    );
    assert_eq!(wait(&mut arr, 3700), vec![]);
    assert_eq!((arr.location(), arr.source()), (Some(C), Source::Log));

    // ESI saw it leave for K, so that isn't held for long.
    let mut arr = arr_in_a();
    esi_says(&mut arr, 3600, K);
    assert_eq!(
        read_at_once(&mut arr, 3600, &[(60, b), (120, c), (180, k)]),
        vec![
            jumped(A, B, 60),
            jumped(B, C, 120),
            held(C, K),
            was_a_jump(C, K, 180)
        ]
    );

    // ESI is behind the last line all the same.
    let mut arr = arr_in_a();
    esi_says(&mut arr, 3600, B);
    assert_eq!(
        read_at_once(&mut arr, 3600, &[(60, b), (120, c)]),
        vec![jumped(A, B, 60), jumped(B, C, 120)]
    );
    assert_eq!(esi_sees(&mut arr, 3605, B, C), vec![], "the log's jump");
}

/// C6, J1: during short trouble with reading ESI misses B, which the log has.
#[test]
fn a_jump_that_esi_skips_is_mapped_from_the_log_after_trouble() {
    let mut arr = arr_in_a();
    trouble(&mut arr, 9);
    assert_eq!(esi_sees(&mut arr, 15, A, C), vec![]);
    trouble_over(&mut arr, 17);
    let lines = [(9, Place::System(B)), (14, Place::System(C))];
    assert_eq!(
        read_at_once(&mut arr, 17, &lines),
        vec![jumped(A, B, 9), jumped(B, C, 14)]
    );
    assert_eq!(wait(&mut arr, 100), vec![]);
    assert_eq!((arr.location(), arr.source()), (Some(C), Source::Log));
}

/// J1 with J2 and C5: the log itself doesn't tell the jump to where ESI is,
/// but it says where that began. ESI tells it.
#[test]
fn a_jump_the_log_leaves_to_esi_starts_where_the_line_before_has_the_character() {
    for last in [logged_in(20, Place::System(C)), logged(20, Place::Unusable)] {
        let mut arr = arr_in_a();
        assert_eq!(esi_sees(&mut arr, 21, A, C), vec![]);
        assert_eq!(
            arr.hear_all(&[logged(10, Place::System(B)), last], at(22)),
            vec![jumped(A, B, 10), jumped(B, C, 21)]
        );
        assert_eq!(arr.location(), Some(C));
    }
}

/// S57 with J1: ESI's system isn't among several lines read at once.
#[test]
fn lines_that_do_not_name_the_system_esi_saw_come_after_it() {
    let mut arr = arr_in_a();
    assert_eq!(esi_sees(&mut arr, 10, A, B), vec![]);
    let lines = [(12, Place::System(C)), (18, Place::System(D))];
    assert_eq!(
        read_at_once(&mut arr, 19, &lines),
        vec![jumped(A, B, 10), jumped(B, C, 12), jumped(C, D, 18)]
    );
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

/// C3, C8, H5: whether Arr got to K isn't settled, so the jump that the log
/// missed doesn't start there.
#[test]
fn a_missed_jump_during_a_hold_starts_where_esi_saw_the_character() {
    let mut arr = arr_in_a();
    assert_eq!(log(&mut arr, 10, K), vec![held(A, K)]);
    assert_eq!(esi_sees(&mut arr, 20, A, B), vec![]);
    assert_eq!(wait(&mut arr, 30), vec![jumped(A, B, 20)]);
    esi_says(&mut arr, 35, B);
    assert_eq!(wait(&mut arr, 40), vec![was_dropped(A, K)]);
    assert_eq!(arr.location(), Some(B));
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

/// The log can't be read from `secs` on.
fn trouble(arr: &mut JumpSource, secs: u64) {
    assert_eq!(arr.hear(Input::Log(LogNews::Trouble), at(secs)), vec![]);
}

/// The log can be read again at `secs`.
fn trouble_over(arr: &mut JumpSource, secs: u64) -> Vec<Outcome> {
    arr.hear(Input::Log(LogNews::TroubleOver), at(secs))
}

/// Arr, whose log couldn't be read for 10 s, in A at 20 s.
fn arr_by_esi_in_a() -> JumpSource {
    let mut arr = arr_in_a();
    trouble(&mut arr, 10);
    assert_eq!(wait(&mut arr, 20), vec![]);
    assert_eq!(arr.source(), Source::Esi(EsiReason::Unreadable));
    assert_eq!(trouble_over(&mut arr, 20), vec![]);
    esi_says(&mut arr, 20, A);
    arr
}

/// S58 (C4): the change that comes too soon isn't believed. That the first
/// one is mapped is accepted (X6).
#[test]
fn esi_takes_over_from_a_log_that_flaps() {
    let mut arr = arr_in_a();
    assert_eq!(log(&mut arr, 10, B), vec![jumped(A, B, 10)]);
    assert_eq!(log(&mut arr, 14, A), vec![]);
    assert_eq!(arr.source(), Source::Esi(EsiReason::Mismatch));
    assert_eq!(arr.location(), Some(A), "both say so");

    // The first was the real jump. The log has told it.
    assert_eq!(esi_sees(&mut arr, 16, A, B), vec![]);
    assert_eq!(arr.location(), Some(B));
    assert_eq!(wait(&mut arr, 100), vec![]);
}

/// S59 (C4): 5 s apart is no flapping, whenever the lines are read.
#[test]
fn changes_stamped_5_s_apart_are_both_jumps() {
    let mut arr = arr_in_a();
    arr.hear(logged(10, Place::System(B)), at(60));
    let heard = arr.hear(logged(15, Place::System(A)), at(60));
    assert_eq!(heard, vec![jumped(B, A, 15)]);
    assert_eq!(arr.source(), Source::Log);

    // And flapping isn't excused by reading late.
    arr.hear(logged(30, Place::System(B)), at(60));
    let heard = arr.hear(logged(34, Place::System(A)), at(90));
    assert_eq!(heard, vec![]);
    assert_eq!(arr.source(), Source::Esi(EsiReason::Mismatch));
}

/// C4 with J2: the client names a system when it starts, and may jump soon
/// after.
#[test]
fn a_change_soon_after_a_starting_point_is_no_flapping() {
    let mut arr = arr_in_a();
    arr.hear(logged_in(10, Place::System(C)), at(10));
    assert_eq!(log(&mut arr, 13, B), vec![jumped(C, B, 13)]);
}

/// S60 (C4, C8, H5): a flapping change doesn't settle a held jump either.
#[test]
fn a_flapping_log_never_gets_its_held_jump_mapped() {
    let mut arr = arr_in_a();
    assert_eq!(log(&mut arr, 10, K), vec![held(A, K)]);
    assert_eq!(log(&mut arr, 12, A), vec![]);
    assert_eq!(arr.source(), Source::Esi(EsiReason::Mismatch));
    for secs in [15, 20, 25, 30, 35] {
        esi_says(&mut arr, secs, A);
    }
    assert_eq!(wait(&mut arr, 39), vec![]);
    assert_eq!(wait(&mut arr, 40), vec![was_dropped(A, K)]);
    assert_eq!(arr.location(), Some(A));
}

/// C8, H6: a flapping log that ESI agrees with again has left the system of
/// its held jump, so what it names next says nothing about that. ESI never
/// names it.
#[test]
fn a_later_jump_does_not_settle_the_held_one_of_a_log_that_flapped() {
    let mut arr = arr_in_a();
    assert_eq!(log(&mut arr, 5, K), vec![held(A, K)]);
    assert_eq!(log(&mut arr, 7, A), vec![]);
    assert_eq!(log(&mut arr, 15, B), vec![]);
    assert_eq!(esi_sees(&mut arr, 17, A, B), vec![jumped(A, B, 17)]);
    assert_eq!(arr.source(), Source::Log);

    assert_eq!(log(&mut arr, 27, C), vec![jumped(B, C, 27)]);
    // ESI is behind the log, which is no reason to doubt that jump.
    esi_says(&mut arr, 30, B);
    assert_eq!(wait(&mut arr, 34), vec![]);
    assert_eq!(wait(&mut arr, 35), vec![was_dropped(A, K)]);
    assert_eq!((arr.location(), arr.source()), (Some(C), Source::Log));
    assert_eq!(esi_sees(&mut arr, 36, B, C), vec![], "the log's jump");
    assert_eq!(wait(&mut arr, 100), vec![]);
    assert_eq!((arr.location(), arr.source()), (Some(C), Source::Log));
}

/// C8, H6: the same, but the next change has to be held too. Only one can
/// be, and ESI has said that Arr isn't in K.
#[test]
fn a_later_held_jump_replaces_that_of_a_log_that_flapped() {
    for next in [K, L] {
        let mut arr = arr_in_a();
        log(&mut arr, 5, K);
        log(&mut arr, 7, A);
        esi_says(&mut arr, 10, A);
        assert_eq!(log(&mut arr, 15, A), vec![]);
        assert_eq!(arr.source(), Source::Log);

        let replaced = vec![was_dropped(A, K), held(A, next)];
        assert_eq!(log(&mut arr, 20, next), replaced);
        let settled = vec![was_a_jump(A, next, 20)];
        assert_eq!(esi_sees(&mut arr, 25, A, next), settled);
        assert_eq!(wait(&mut arr, 100), vec![]);
        assert_eq!((arr.location(), arr.source()), (Some(next), Source::Log));
    }
}

/// S60 with C7: also if the log has become the source again by then, as it
/// names A once more.
#[test]
fn a_log_that_recovers_from_flapping_does_not_get_its_held_jump_mapped() {
    let mut arr = arr_in_a();
    log(&mut arr, 10, K);
    log(&mut arr, 12, A);
    esi_says(&mut arr, 15, A);
    assert_eq!(log(&mut arr, 20, A), vec![]);
    assert_eq!(arr.source(), Source::Log);

    esi_says(&mut arr, 35, A);
    assert_eq!(wait(&mut arr, 39), vec![]);
    assert_eq!(wait(&mut arr, 40), vec![was_dropped(A, K)]);
    assert_eq!((arr.location(), arr.source()), (Some(A), Source::Log));

    // Nobody has told of a jump to K, so a real one counts.
    assert_eq!(esi_sees(&mut arr, 45, A, K), vec![]);
    assert_eq!(wait(&mut arr, 55), vec![jumped(A, K, 45)]);
}

/// C4, C8: as S60, but the held jump was the real one.
#[test]
fn esi_settles_the_held_jump_of_a_flapping_log() {
    let mut arr = arr_in_a();
    log(&mut arr, 10, K);
    log(&mut arr, 12, A);
    assert_eq!(esi_sees(&mut arr, 15, A, K), vec![was_a_jump(A, K, 10)]);
    assert_eq!(arr.location(), Some(K));
    assert_eq!(wait(&mut arr, 100), vec![]);
}

/// S61 (C5): only ESI knows which system it was.
#[test]
fn esi_reports_the_jump_to_a_system_whose_name_is_unusable() {
    let mut arr = arr_in_a();
    assert_eq!(arr.hear(logged(10, Place::Unusable), at(10)), vec![]);
    assert_eq!(arr.source(), Source::Esi(EsiReason::NotUnderstood));
    assert_eq!(arr.location(), Some(A));
    assert_eq!(esi_sees(&mut arr, 15, A, K), vec![jumped(A, K, 15)]);

    // ESI saw it first.
    let mut arr = arr_in_a();
    assert_eq!(esi_sees(&mut arr, 8, A, K), vec![]);
    let heard = arr.hear(logged(10, Place::Unusable), at(10));
    assert_eq!(heard, vec![jumped(A, K, 8)]);
}

/// C5: an old log can end with one, too.
#[test]
fn a_log_that_begins_with_an_unusable_name_is_no_source() {
    let mut arr = JumpSource::default();
    arr.hear(already_logged(0, Place::Unusable), at(0));
    assert_eq!(arr.source(), Source::Esi(EsiReason::NotUnderstood));
}

/// S62 (C6): trouble for less than 10 s costs nothing.
#[test]
fn short_trouble_with_reading_changes_nothing() {
    let mut arr = arr_in_a();
    trouble(&mut arr, 10);
    assert_eq!(esi_sees(&mut arr, 17, A, B), vec![]);
    assert_eq!(trouble_over(&mut arr, 19), vec![]);
    let heard = arr.hear(logged(15, Place::System(B)), at(19));
    assert_eq!(heard, vec![jumped(A, B, 15)]);
    assert_eq!(wait(&mut arr, 100), vec![]);
    assert_eq!(arr.source(), Source::Log);
}

/// S63 (C6). What ESI saw meanwhile is then ESI's to tell.
#[test]
fn esi_takes_over_after_10_s_of_trouble_with_reading() {
    let mut arr = arr_in_a();
    trouble(&mut arr, 10);
    assert_eq!(esi_sees(&mut arr, 17, A, B), vec![]);
    assert_eq!(wait(&mut arr, 19), vec![]);
    assert_eq!(arr.source(), Source::Log);
    assert_eq!(wait(&mut arr, 20), vec![jumped(A, B, 17)]);
    assert_eq!(arr.source(), Source::Esi(EsiReason::Unreadable));
    assert_eq!(esi_sees(&mut arr, 25, B, C), vec![jumped(B, C, 25)]);
}

/// C6, N3: also when no log was found before the trouble, such as with the
/// folder. If there is none after it either, that is the reason again.
#[test]
fn trouble_without_a_log_is_a_reason_only_while_it_lasts() {
    let mut arr = JumpSource::default();
    trouble(&mut arr, 0);
    wait(&mut arr, 9);
    assert_eq!(arr.source(), Source::Esi(EsiReason::NoLog));
    wait(&mut arr, 10);
    assert_eq!(arr.source(), Source::Esi(EsiReason::Unreadable));
    trouble_over(&mut arr, 60);
    assert_eq!(arr.source(), Source::Esi(EsiReason::NoLog));
}

/// C1, C6: ESI is still behind the log when it takes over. Arr doesn't go
/// back to A meanwhile, and the jump isn't told twice.
#[test]
fn esi_catches_up_after_it_has_taken_over() {
    let mut arr = arr_in_a();
    assert_eq!(log(&mut arr, 3, B), vec![jumped(A, B, 3)]);
    assert_eq!(log(&mut arr, 9, C), vec![jumped(B, C, 9)]);
    trouble(&mut arr, 10);
    wait(&mut arr, 20);
    assert_eq!(arr.source(), Source::Esi(EsiReason::Unreadable));
    esi_says(&mut arr, 20, A);
    assert_eq!(arr.location(), Some(C));

    assert_eq!(esi_sees(&mut arr, 25, A, C), vec![]);
    assert_eq!(esi_sees(&mut arr, 60, C, D), vec![jumped(C, D, 60)]);
    assert_eq!(arr.location(), Some(D));

    // Or it never does: then Arr is where ESI says after 30 s (C2).
    let mut arr = arr_in_a();
    log(&mut arr, 9, B);
    trouble(&mut arr, 10);
    wait(&mut arr, 20);
    esi_says(&mut arr, 35, A);
    assert_eq!(wait(&mut arr, 38), vec![]);
    assert_eq!(arr.location(), Some(B));
    assert_eq!(wait(&mut arr, 39), vec![]);
    assert_eq!(arr.location(), Some(A));
    assert_eq!(arr.source(), Source::Esi(EsiReason::Unreadable));
}

/// S64 (C7): the line is only where the log starts again.
#[test]
fn a_log_that_names_the_system_esi_does_is_the_source_again() {
    let mut arr = arr_by_esi_in_a();
    assert_eq!(esi_sees(&mut arr, 25, A, B), vec![jumped(A, B, 25)]);
    assert_eq!(log(&mut arr, 30, B), vec![]);
    assert_eq!((arr.location(), arr.source()), (Some(B), Source::Log));
    assert_eq!(log(&mut arr, 40, C), vec![jumped(B, C, 40)]);
}

/// C7: usually the log names a system some seconds before ESI does. The
/// jump is still ESI's to tell, even if it takes ESI longer to settle it.
#[test]
fn esi_naming_the_system_the_log_named_makes_the_log_the_source_again() {
    let mut arr = arr_by_esi_in_a();
    assert_eq!(log(&mut arr, 30, B), vec![]);
    assert_eq!(arr.location(), Some(A));
    assert_eq!(arr.source(), Source::Esi(EsiReason::Unreadable));
    assert_eq!(esi_sees(&mut arr, 35, A, B), vec![jumped(A, B, 35)]);
    assert_eq!((arr.location(), arr.source()), (Some(B), Source::Log));

    let mut arr = arr_by_esi_in_a();
    log(&mut arr, 30, K);
    assert_eq!(answer(&mut arr, 35, docked(35, K)), vec![]);
    assert_eq!(arr.source(), Source::Log);
    let heard = arr.hear(esi_jump(35, A, K, false), at(40));
    assert_eq!(heard, vec![jumped(A, K, 35)]);
}

/// S65 (C7): there is nothing to compare the line with.
#[test]
fn a_log_is_the_source_again_after_30_s_while_esi_is_silent() {
    let mut arr = arr_by_esi_in_a();
    log(&mut arr, 100, B);
    assert_eq!(wait(&mut arr, 129), vec![]);
    assert_eq!(arr.location(), Some(A));
    assert_eq!(arr.source(), Source::Esi(EsiReason::Unreadable));
    assert_eq!(wait(&mut arr, 130), vec![]);
    assert_eq!((arr.location(), arr.source()), (Some(B), Source::Log));
    assert_eq!(log(&mut arr, 140, C), vec![jumped(B, C, 140)]);
}

/// C2, C7: ESI isn't silent if it was asked in the last 10 s of the 30, and
/// if it was asked before that, it is.
#[test]
fn only_the_last_10_s_tell_whether_esi_is_silent() {
    for (asked, is_silent) in [(119, true), (120, false)] {
        // C7: ESI names another system than the new line.
        let mut arr = arr_by_esi_in_a();
        log(&mut arr, 100, B);
        esi_says(&mut arr, asked, A);
        wait(&mut arr, 130);
        wait(&mut arr, 200);
        assert_eq!(arr.source() == Source::Log, is_silent);

        // C2.
        let mut arr = arr_in_a();
        log(&mut arr, 100, B);
        esi_says(&mut arr, asked, A);
        wait(&mut arr, 130);
        assert_eq!(arr.source() == Source::Log, is_silent);
    }
}

/// S66 (C7, J2): the client was started again.
#[test]
fn a_new_file_makes_the_log_the_source_again() {
    let mut arr = arr_by_esi_in_a();
    assert_eq!(arr.hear(logged_in(30, Place::System(C)), at(30)), vec![]);
    assert_eq!((arr.location(), arr.source()), (Some(C), Source::Log));
    assert_eq!(log(&mut arr, 40, B), vec![jumped(C, B, 40)]);
}

/// S67 (C8): ESI settles it, and doesn't tell the same jump itself.
#[test]
fn a_jump_held_when_esi_takes_over_is_mapped_once() {
    let mut arr = arr_in_a();
    assert_eq!(log(&mut arr, 10, K), vec![held(A, K)]);
    trouble(&mut arr, 11);
    assert_eq!(wait(&mut arr, 21), vec![]);
    assert_eq!(arr.source(), Source::Esi(EsiReason::Unreadable));
    assert_eq!(arr.location(), Some(K), "still held");

    assert_eq!(esi_sees(&mut arr, 25, A, K), vec![was_a_jump(A, K, 10)]);
    assert_eq!(wait(&mut arr, 100), vec![]);
    assert_eq!(arr.location(), Some(K));
}

/// S68 (C8, H4).
#[test]
fn a_jump_held_when_esi_takes_over_is_mapped_after_30_s_of_silence() {
    let mut arr = arr_in_a();
    assert_eq!(log(&mut arr, 10, K), vec![held(A, K)]);
    trouble(&mut arr, 11);
    assert_eq!(wait(&mut arr, 21), vec![]);
    assert_eq!(arr.source(), Source::Esi(EsiReason::Unreadable));
    assert_eq!(wait(&mut arr, 39), vec![]);
    assert_eq!(wait(&mut arr, 40), vec![was_a_jump(A, K, 10)]);
}

/// C8, J2: a new file starts while a jump is held and ESI is the source.
#[test]
fn a_held_jump_survives_every_change_of_source() {
    let mut arr = arr_in_a();
    log(&mut arr, 10, K);
    trouble(&mut arr, 11);
    wait(&mut arr, 21);
    trouble_over(&mut arr, 23);
    assert_eq!(arr.hear(logged_in(23, Place::System(K)), at(23)), vec![]);
    assert_eq!(arr.source(), Source::Log);
    assert_eq!(esi_sees(&mut arr, 25, A, K), vec![was_a_jump(A, K, 10)]);
}

/// S74: ESI is silent and Local was stuck, so B is missing and the
/// connection is false: accepted (X5).
#[test]
fn a_line_that_spans_two_jumps_is_mapped_as_one() {
    let mut arr = arr_in_a();
    // A→B happens at 100, and nobody says so.
    assert_eq!(log(&mut arr, 120, C), vec![jumped(A, C, 120)]);
}

/// S76: jumps made while ESI is the source and silent are lost: accepted
/// (X9).
#[test]
fn jumps_logged_while_esi_is_the_source_and_silent_are_lost() {
    let mut arr = arr_by_esi_in_a();
    assert_eq!(log(&mut arr, 100, B), vec![]);
    assert_eq!(log(&mut arr, 110, C), vec![]);
    assert_eq!(wait(&mut arr, 139), vec![]);
    assert_ne!(arr.source(), Source::Log, "the 30 s run from C");
    assert_eq!(wait(&mut arr, 140), vec![]);
    assert_eq!((arr.location(), arr.source()), (Some(C), Source::Log));
}

/// Arr's log isn't read any more from `secs` on, or in another folder.
fn gone(arr: &mut JumpSource, secs: u64) -> Vec<Outcome> {
    arr.hear(Input::Log(LogNews::Gone), at(secs))
}

/// F4: at once, so what ESI saw needn't wait for the log any more.
#[test]
fn esi_takes_over_at_once_when_the_log_is_gone() {
    let mut arr = arr_in_a();
    assert_eq!(esi_sees(&mut arr, 10, A, B), vec![]);
    assert_eq!(gone(&mut arr, 11), vec![jumped(A, B, 10)]);
    assert_eq!(arr.source(), Source::Esi(EsiReason::NoLog));
    assert_eq!(arr.location(), Some(B));
    assert_eq!(esi_sees(&mut arr, 20, B, C), vec![jumped(B, C, 20)]);
}

/// F4, N3: whatever was wrong with the log is gone with it.
#[test]
fn trouble_with_a_log_that_is_gone_is_over() {
    let mut arr = arr_in_a();
    trouble(&mut arr, 5);
    gone(&mut arr, 8);
    wait(&mut arr, 100);
    assert_eq!(arr.source(), Source::Esi(EsiReason::NoLog));
}

/// S99 (C8).
#[test]
fn a_jump_held_when_the_log_goes_is_settled_as_ever() {
    for is_esi_silent in [false, true] {
        let mut arr = arr_in_a();
        assert_eq!(log(&mut arr, 10, K), vec![held(A, K)]);
        assert_eq!(gone(&mut arr, 12), vec![]);
        assert_eq!(arr.location(), Some(K), "still held");

        let settled = vec![was_a_jump(A, K, 10)];
        if is_esi_silent {
            // H4.
            assert_eq!(wait(&mut arr, 39), vec![]);
            assert_eq!(wait(&mut arr, 40), settled);
        } else {
            assert_eq!(esi_sees(&mut arr, 15, A, K), settled);
            assert_eq!(wait(&mut arr, 100), vec![]);
        }
    }
}

/// C8 and J2: the folder changed during a hold, and the character's log in
/// the new one is from another day. It says nothing about where the character
/// is now, so what ESI says about K counts as ever.
#[test]
fn an_old_log_read_during_a_hold_leaves_it_to_esi() {
    for ends_in in [A, B, K] {
        for is_esi_silent in [false, true] {
            let mut arr = arr_in_a();
            assert_eq!(log(&mut arr, 10, K), vec![held(A, K)]);
            assert_eq!(gone(&mut arr, 12), vec![]);
            let old = already_logged(0, Place::System(ends_in));
            assert_eq!(arr.hear(old, at(12)), vec![]);

            let settled = vec![was_a_jump(A, K, 10)];
            if is_esi_silent {
                assert_eq!(wait(&mut arr, 39), vec![]);
                assert_eq!(wait(&mut arr, 40), settled);
            } else {
                assert_eq!(answer(&mut arr, 11, in_space(11, A)), vec![]);
                assert_eq!(esi_sees(&mut arr, 15, A, K), settled);
                assert_eq!(arr.location(), Some(K));
            }
            assert_eq!(wait(&mut arr, 100), vec![]);
        }
    }
}

/// C1, F4: as with any log that ESI takes over from.
#[test]
fn a_logged_jump_is_not_told_again_when_esi_sees_it_after_the_log_is_gone() {
    let mut arr = arr_in_a();
    assert_eq!(log(&mut arr, 10, B), vec![jumped(A, B, 10)]);
    gone(&mut arr, 11);
    assert_eq!(answer(&mut arr, 12, in_space(12, A)), vec![]);
    assert_eq!(arr.location(), Some(B));
    assert_eq!(esi_sees(&mut arr, 15, A, B), vec![]);
    assert_eq!(esi_sees(&mut arr, 25, B, C), vec![jumped(B, C, 25)]);
}

/// S100 (J2): what was written meanwhile was for ESI to see.
#[test]
fn a_log_read_again_begins_with_a_starting_point() {
    let mut arr = arr_in_a();
    gone(&mut arr, 10);
    let old = already_logged(20, Place::System(B));
    assert_eq!(arr.hear(old, at(30)), vec![]);
    assert_eq!((arr.location(), arr.source()), (Some(A), Source::Log));
    assert_eq!(log(&mut arr, 40, C), vec![jumped(B, C, 40)]);
}
