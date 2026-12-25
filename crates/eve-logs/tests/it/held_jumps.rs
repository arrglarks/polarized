//! Logged changes of system that may be respawns: held until ESI settles
//! them, or stays silent for 30 s (section 3 of #541). S, X and rule numbers
//! are those of #541.
//!
//! Unless a test says otherwise, Arr's log is the jump source, it was in A
//! when Polarized began to follow it, and ESI last said A, undocked.

use polarized_core::SystemId;
use polarized_esi::LocationAnswer;
use polarized_eve_logs::{Input, JumpSource, Outcome, Place, Settlement};

use crate::common::{A, B, C, K, L, arr_in_a, at, docked, in_space, logged, logged_in, ship};

const THERA: SystemId = SystemId(31000005);
const CAPSULE: u32 = 670;
const GOLDEN_CAPSULE: u32 = 33328;
const HERON: u32 = 605;

/// The jump from `from` to `to` at `secs`, never held.
fn jumped(from: SystemId, to: SystemId, secs: u64) -> Outcome {
    let at = at(secs);
    Outcome::Jumped { from, to, at }
}

/// The outcome that the change from `from` to `to` is held.
fn held(from: SystemId, to: SystemId) -> Outcome {
    Outcome::Held { from, to }
}

/// The outcome that the held change from `from` to `to`, logged at `secs`,
/// was a jump.
fn was_a_jump(from: SystemId, to: SystemId, secs: u64) -> Outcome {
    let how = Settlement::Jumped { at: at(secs) };
    Outcome::Settled { from, to, how }
}

/// The outcome that the held change from `from` to `to` was a respawn.
fn was_a_respawn(from: SystemId, to: SystemId) -> Outcome {
    let how = Settlement::Respawned;
    Outcome::Settled { from, to, how }
}

/// ESI gives `answer` at `secs`.
fn answer(arr: &mut JumpSource, secs: u64, answer: LocationAnswer) -> Vec<Outcome> {
    arr.hear(Input::EsiAnswer(answer), at(secs))
}

/// Arr's log names `system` at `secs`.
fn log(arr: &mut JumpSource, secs: u64, system: SystemId) -> Vec<Outcome> {
    arr.hear(logged(secs, Place::System(system)), at(secs))
}

/// Time passes until `secs`, and nothing is learned.
fn wait(arr: &mut JumpSource, secs: u64) -> Vec<Outcome> {
    arr.hear(Input::Tick, at(secs))
}

/// Arr, whose log named K at 10 s.
fn arr_held_in_k() -> JumpSource {
    let mut arr = arr_in_a();
    assert_eq!(log(&mut arr, 10, K), vec![held(A, K)]);
    arr
}

/// S35: nobody wakes up in space.
#[test]
fn a_held_change_is_a_jump_once_esi_says_undocked() {
    let mut arr = arr_held_in_k();
    assert_eq!(arr.location(), Some(K));

    let heard = answer(&mut arr, 15, in_space(15, K));
    assert_eq!(heard, vec![was_a_jump(A, K, 10)]);
    assert_eq!(answer(&mut arr, 20, in_space(20, K)), vec![], "once");
}

/// S36: a clone wakes up in a capsule.
#[test]
fn a_held_change_is_a_jump_if_esi_says_docked_in_a_ship() {
    let mut arr = arr_held_in_k();
    let in_a_heron = LocationAnswer {
        ship: ship(15, HERON),
        ..docked(15, K)
    };
    assert_eq!(answer(&mut arr, 15, in_a_heron), vec![was_a_jump(A, K, 10)]);
}

/// S37, S38. Thera is the only J-space system one can respawn in. A pilot in
/// a capsule who jumps and docks before ESI sees them in space is taken for
/// a respawn too: accepted (S72, X3).
#[test]
fn a_held_change_is_a_respawn_if_esi_says_docked_in_a_capsule() {
    for (there, capsule) in [(K, CAPSULE), (K, GOLDEN_CAPSULE), (THERA, CAPSULE)] {
        let mut arr = arr_in_a();
        assert_eq!(log(&mut arr, 10, there), vec![held(A, there)]);

        let in_a_capsule = LocationAnswer {
            ship: ship(15, capsule),
            ..docked(15, there)
        };
        let heard = answer(&mut arr, 15, in_a_capsule);
        assert_eq!(heard, vec![was_a_respawn(A, there)]);
        assert_eq!(arr.location(), Some(there));
    }
}

/// S39 (H3): what it flew before the change says nothing.
#[test]
fn only_a_ship_read_after_the_change_settles_it() {
    let mut arr = arr_held_in_k();
    assert_eq!(answer(&mut arr, 15, docked(15, K)), vec![], "no ship yet");
    let before = LocationAnswer {
        ship: ship(5, HERON),
        ..docked(15, K)
    };
    assert_eq!(answer(&mut arr, 15, before), vec![], "asked before");

    let after = LocationAnswer {
        ship: ship(20, CAPSULE),
        ..docked(15, K)
    };
    assert_eq!(answer(&mut arr, 20, after), vec![was_a_respawn(A, K)]);
}

/// H3: ESI is still in the system the character left.
#[test]
fn an_answer_that_names_another_system_settles_nothing() {
    let mut arr = arr_held_in_k();
    assert_eq!(answer(&mut arr, 15, in_space(15, A)), vec![]);
    let heard = answer(&mut arr, 20, in_space(20, K));
    assert_eq!(heard, vec![was_a_jump(A, K, 10)]);
}

/// S48: ESI saw the change before the log named it.
#[test]
fn a_change_esi_saw_first_is_settled_at_once() {
    let mut arr = arr_in_a();
    assert_eq!(answer(&mut arr, 8, in_space(8, K)), vec![]);
    assert_eq!(log(&mut arr, 10, K), vec![held(A, K), was_a_jump(A, K, 10)]);
}

/// H3: as S48, but docked, and the ship is asked for later.
#[test]
fn a_change_esi_saw_first_can_be_settled_by_the_ship() {
    let mut arr = arr_in_a();
    answer(&mut arr, 8, docked(8, K));
    assert_eq!(log(&mut arr, 10, K), vec![held(A, K)]);

    let in_a_capsule = LocationAnswer {
        ship: ship(12, CAPSULE),
        ..docked(8, K)
    };
    let heard = answer(&mut arr, 12, in_a_capsule);
    assert_eq!(heard, vec![was_a_respawn(A, K)]);
}

/// H3: the answer was asked for just before the change was read, and came
/// just after.
#[test]
fn the_answer_in_which_esi_saw_the_change_settles_it_however_it_crosses_the_log() {
    let mut arr = arr_held_in_k();
    let heard = answer(&mut arr, 11, in_space(9, K));
    assert_eq!(heard, vec![was_a_jump(A, K, 10)]);
}

/// H3: ESI's answer about K is from when the character was there before.
/// ESI either hasn't noticed that it left, or has only now noticed the first
/// visit.
#[test]
fn an_answer_from_an_earlier_visit_settles_nothing() {
    for esi_sees_the_first_visit in [12, 22] {
        let mut arr = arr_in_a();
        log(&mut arr, 10, K);
        if esi_sees_the_first_visit == 12 {
            answer(&mut arr, 12, in_space(12, K));
        }
        log(&mut arr, 20, B);
        if esi_sees_the_first_visit == 22 {
            answer(&mut arr, 22, in_space(22, K));
        }
        assert_eq!(log(&mut arr, 30, K), vec![held(B, K)]);

        let heard = answer(&mut arr, 35, in_space(35, K));
        assert_eq!(heard, vec![was_a_jump(B, K, 30)]);
    }
}

/// S40, and S34 with an expired login (J6): ESI answers nothing. A pod death
/// or a self-destruct in space is mapped then too: accepted (S70, X1).
#[test]
fn a_held_change_is_a_jump_after_30_s_of_silence() {
    let mut arr = arr_held_in_k();
    assert_eq!(wait(&mut arr, 39), vec![]);
    assert_eq!(wait(&mut arr, 40), vec![was_a_jump(A, K, 10)]);
    assert_eq!(wait(&mut arr, 41), vec![], "once");
}

/// H4: the 30 s run from when the line was read, as after a sleep.
#[test]
fn a_line_read_late_is_held_for_30_s_all_the_same() {
    let mut arr = arr_in_a();
    let heard = arr.hear(logged(10, Place::System(K)), at(3600));
    assert_eq!(heard, vec![held(A, K)]);
    assert_eq!(wait(&mut arr, 3629), vec![]);
    assert_eq!(wait(&mut arr, 3630), vec![was_a_jump(A, K, 10)]);
}

/// S41: a clone jump starts docked. A character that undocks and jumps
/// straight to known space has its jump missed: accepted (S71, X2).
#[test]
fn a_change_from_a_station_is_a_respawn_after_30_s_of_silence() {
    let mut arr = arr_in_a();
    answer(&mut arr, 5, docked(5, A));
    log(&mut arr, 10, K);
    assert_eq!(wait(&mut arr, 39), vec![]);
    assert_eq!(wait(&mut arr, 40), vec![was_a_respawn(A, K)]);
}

/// H4: ESI saw the change first, and has answered nothing about it since but
/// that the character is docked. Its last word on A still counts.
#[test]
fn what_esi_last_said_of_the_system_left_counts_even_if_it_saw_the_change_first() {
    let mut arr = arr_in_a();
    answer(&mut arr, 5, docked(5, A));
    answer(&mut arr, 9, docked(9, K));
    assert_eq!(log(&mut arr, 10, K), vec![held(A, K)]);
    assert_eq!(wait(&mut arr, 40), vec![was_a_respawn(A, K)]);
}

/// S42: since ESI's last answer Arr has undocked.
#[test]
fn a_logged_jump_shows_that_the_character_has_undocked() {
    let mut arr = arr_in_a();
    answer(&mut arr, 5, docked(5, A));
    log(&mut arr, 10, B);
    assert_eq!(log(&mut arr, 60, K), vec![held(B, K)]);
    assert_eq!(wait(&mut arr, 89), vec![]);
    assert_eq!(wait(&mut arr, 90), vec![was_a_jump(B, K, 60)]);

    // Even once it is back where ESI saw it docked.
    let mut arr = arr_in_a();
    answer(&mut arr, 5, docked(5, A));
    log(&mut arr, 10, B);
    log(&mut arr, 20, A);
    log(&mut arr, 30, K);
    assert_eq!(wait(&mut arr, 60), vec![was_a_jump(A, K, 30)]);
}

/// S44: an answer from before the last 10 s of the 30 is only late (C1).
#[test]
fn esi_is_silent_if_it_says_nothing_in_the_last_10_s() {
    let mut arr = arr_held_in_k();
    answer(&mut arr, 13, in_space(13, A));
    answer(&mut arr, 29, in_space(29, A));
    assert_eq!(wait(&mut arr, 39), vec![]);
    assert_eq!(wait(&mut arr, 40), vec![was_a_jump(A, K, 10)]);
}

/// "Docked" without a ship says no more than silence, and neither does
/// Abyssal deadspace, which the log calls "Unknown" (J4).
#[test]
fn an_answer_that_neither_settles_nor_contradicts_is_silence() {
    const ABYSSAL: SystemId = SystemId(32000001);
    for said in [docked(35, K), in_space(35, ABYSSAL)] {
        let mut arr = arr_held_in_k();
        assert_eq!(answer(&mut arr, 35, said), vec![]);
        assert_eq!(wait(&mut arr, 39), vec![]);
        assert_eq!(wait(&mut arr, 40), vec![was_a_jump(A, K, 10)]);
    }
}

/// H5: ESI says that the character isn't in K. For now the jump stays held:
/// only an answer that names K or another logged change settles it.
#[test]
fn a_change_that_esi_contradicts_is_not_mapped_after_30_s() {
    let mut arr = arr_held_in_k();
    answer(&mut arr, 30, in_space(30, A));
    assert_eq!(wait(&mut arr, 40), vec![]);
    assert_eq!(wait(&mut arr, 100), vec![]);
}

/// S45 (H6): whoever goes on by the next hole was there.
#[test]
fn another_logged_change_settles_the_held_one_as_a_jump() {
    let mut arr = arr_held_in_k();
    assert_eq!(
        log(&mut arr, 30, B),
        vec![was_a_jump(A, K, 10), jumped(K, B, 30)]
    );
    assert_eq!(arr.location(), Some(B));
}

/// S25 (J1, H6): lines that waited come out in order, each with its own
/// time.
#[test]
fn several_changes_read_at_once_come_out_in_order() {
    let mut arr = arr_in_a();
    let lines = [(60, B), (120, C), (180, K), (240, L)];
    let heard = lines.map(|(secs, to)| arr.hear(logged(secs, Place::System(to)), at(3600)));
    assert_eq!(
        heard.concat(),
        vec![
            jumped(A, B, 60),
            jumped(B, C, 120),
            held(C, K),
            was_a_jump(C, K, 180),
            held(K, L),
        ]
    );
}

/// S73: a clone jump soon after a respawn gets the respawn mapped: accepted
/// (X4).
#[test]
fn leaving_the_system_of_a_respawn_before_esi_settles_it_maps_it() {
    let mut arr = arr_held_in_k();
    assert_eq!(log(&mut arr, 30, L), vec![was_a_jump(A, K, 10), held(K, L)]);
}

/// S46 (J4): the held jump stays held.
#[test]
fn unknown_does_not_settle_a_held_change() {
    let mut arr = arr_held_in_k();
    assert_eq!(arr.hear(logged(30, Place::Unknown), at(30)), vec![]);
    assert_eq!(arr.location(), Some(K));

    let heard = answer(&mut arr, 35, in_space(35, K));
    assert_eq!(heard, vec![was_a_jump(A, K, 10)]);
}

/// J4 with H6: the character did go on from K, by a way that isn't known.
#[test]
fn another_system_after_unknown_settles_a_held_change_too() {
    let mut arr = arr_held_in_k();
    arr.hear(logged(20, Place::Unknown), at(20));
    assert_eq!(
        log(&mut arr, 30, B),
        vec![was_a_jump(A, K, 10), Outcome::Respawned { to: B }]
    );
}

/// S47 (J2): the client was started again during the hold.
#[test]
fn a_new_file_does_not_settle_a_held_change() {
    let mut arr = arr_held_in_k();
    assert_eq!(arr.hear(logged_in(20, Place::System(K)), at(20)), vec![]);
    let heard = answer(&mut arr, 25, in_space(25, K));
    assert_eq!(heard, vec![was_a_jump(A, K, 10)]);
}

/// J2, H3: the new file starts elsewhere, so ESI's answer about K is late.
#[test]
fn a_new_file_that_starts_elsewhere_leaves_the_held_change_to_time() {
    let mut arr = arr_held_in_k();
    assert_eq!(arr.hear(logged_in(20, Place::System(B)), at(20)), vec![]);
    assert_eq!(arr.location(), Some(B));

    assert_eq!(answer(&mut arr, 25, in_space(25, K)), vec![]);
    assert_eq!(answer(&mut arr, 35, in_space(35, B)), vec![]);
    assert_eq!(wait(&mut arr, 40), vec![was_a_jump(A, K, 10)]);
}

/// H7: ESI's answers come too late to change anything.
#[test]
fn a_mapped_jump_is_never_taken_back() {
    let mut arr = arr_held_in_k();
    assert_eq!(wait(&mut arr, 40), vec![was_a_jump(A, K, 10)]);

    let in_a_capsule = LocationAnswer {
        ship: ship(45, CAPSULE),
        ..docked(45, K)
    };
    assert_eq!(answer(&mut arr, 45, in_a_capsule), vec![]);
    assert_eq!(answer(&mut arr, 50, in_space(50, A)), vec![]);
    assert_eq!(wait(&mut arr, 100), vec![]);
}

/// #61, J6: a login renewed during a hold leaves it held.
#[test]
fn a_renewed_login_does_not_settle_a_held_change() {
    let mut arr = arr_held_in_k();
    arr.forget_esi();
    let heard = answer(&mut arr, 20, in_space(20, K));
    assert_eq!(heard, vec![was_a_jump(A, K, 10)]);
}
