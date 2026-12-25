//! The jump source of a character with a Local chat log: arrivals in the log
//! and ESI's answers go in, and what became of the character comes out. S
//! and rule numbers are those of #541.
//!
//! Unless a test says otherwise, Arr's log is the jump source, it was in A
//! when Polarized began to follow it, and ESI last said A.

use polarized_core::SystemId;
use polarized_eve_logs::{EsiReason, Input, JumpSource, Outcome, Place, Source};

use crate::common::{
    A, B, C, G, K, already_logged, arr_in_a, at, esi_jump, in_space, logged, logged_in,
};

/// The jump from `from` to `to` at `secs`.
fn jump(from: SystemId, to: SystemId, secs: u64) -> Vec<Outcome> {
    vec![Outcome::Jumped {
        from,
        to,
        at: at(secs),
    }]
}

/// S23: mapped when it is read, with the time stamped on its line.
#[test]
fn a_logged_jump_into_j_space_is_a_jump_at_once() {
    let mut arr = arr_in_a();
    assert_eq!(arr.source(), Source::Log);

    let heard = arr.hear(logged(10, Place::System(B)), at(11));
    assert_eq!(heard, jump(A, B, 10));
    assert_eq!(arr.location(), Some(B));
}

/// S24: this computer's clock is behind the servers'.
#[test]
fn a_jump_is_never_later_than_this_computers_clock() {
    let mut arr = arr_in_a();
    let heard = arr.hear(logged(13, Place::System(B)), at(10));
    assert_eq!(heard, jump(A, B, 10));
}

/// S26: what the log named before Polarized began to follow it is only
/// where the next jump starts.
#[test]
fn the_old_end_of_a_log_is_where_the_next_jump_starts() {
    let mut arr = JumpSource::default();
    let heard = arr.hear(already_logged(0, Place::System(B)), at(60));
    assert_eq!(heard, vec![]);
    arr.hear(Input::EsiAnswer(in_space(60, B)), at(60));

    let heard = arr.hear(logged(70, Place::System(C)), at(71));
    assert_eq!(heard, jump(B, C, 70));
}

/// S27: the file may be from a session that has ended.
#[test]
fn an_old_log_does_not_say_where_the_character_is() {
    let mut arr = JumpSource::default();
    arr.hear(already_logged(0, Place::System(B)), at(60));
    assert_eq!(arr.location(), None, "ESI hasn't answered yet");

    arr.hear(Input::EsiAnswer(in_space(60, A)), at(60));
    assert_eq!(arr.location(), Some(A));
}

/// J2: another folder is read from now on. Its log is a starting point as at
/// the start.
#[test]
fn an_old_log_found_later_does_not_say_where_the_character_is_either() {
    let mut arr = arr_in_a();
    arr.hear(logged(10, Place::System(B)), at(10));
    arr.hear(Input::EsiAnswer(in_space(15, B)), at(15));
    assert_eq!(
        arr.hear(already_logged(5, Place::System(C)), at(20)),
        vec![]
    );
    assert_eq!((arr.location(), arr.source()), (Some(B), Source::Log));
}

/// S28: the character logged in, perhaps after time on another computer.
#[test]
fn the_first_arrival_of_a_new_file_moves_the_character_without_a_jump() {
    let mut arr = arr_in_a();
    assert_eq!(arr.hear(logged_in(10, Place::System(C)), at(10)), vec![]);
    assert_eq!(arr.location(), Some(C));

    let heard = arr.hear(logged(20, Place::System(B)), at(20));
    assert_eq!(heard, jump(C, B, 20));
}

/// J2: a character without a log gets one when its client starts.
#[test]
fn a_character_that_logs_in_gets_its_log_as_its_source() {
    let mut arr = JumpSource::default();
    arr.hear(Input::EsiAnswer(in_space(0, A)), at(0));
    assert_eq!(arr.source(), Source::Esi(EsiReason::NoLog));

    arr.hear(logged_in(10, Place::System(A)), at(10));
    assert_eq!(arr.source(), Source::Log);
}

/// S33: ESI is asked for no location while it says that the character is
/// offline, so there is no answer at all.
#[test]
fn a_logged_jump_needs_no_answer_from_esi() {
    let mut arr = JumpSource::default();
    arr.hear(already_logged(0, Place::System(A)), at(0));

    assert_eq!(
        arr.hear(logged(10, Place::System(B)), at(10)),
        jump(A, B, 10)
    );
    assert_eq!(arr.location(), Some(B));
}

/// S49: ESI is behind the log, then sees the same jump.
#[test]
fn a_late_answer_does_not_move_the_character_back() {
    let mut arr = arr_in_a();
    assert_eq!(arr.hear(logged(0, Place::System(B)), at(0)), jump(A, B, 0));

    arr.hear(Input::EsiAnswer(in_space(4, A)), at(4));
    assert_eq!(arr.location(), Some(B));

    arr.hear(Input::EsiAnswer(in_space(9, B)), at(9));
    assert_eq!(
        arr.hear(esi_jump(9, A, B, false), at(9)),
        vec![],
        "one jump"
    );
    assert_eq!(arr.location(), Some(B));
}

/// S50: there and back again before ESI has seen any of it.
#[test]
fn esi_catching_up_with_a_jump_there_and_back_changes_nothing() {
    let mut arr = arr_in_a();
    assert_eq!(arr.hear(logged(0, Place::System(B)), at(0)), jump(A, B, 0));
    assert_eq!(
        arr.hear(logged(10, Place::System(A)), at(10)),
        jump(B, A, 10)
    );

    for (secs, from, to) in [(12, A, B), (17, B, A)] {
        arr.hear(Input::EsiAnswer(in_space(secs, to)), at(secs));
        assert_eq!(arr.hear(esi_jump(secs, from, to, false), at(secs)), vec![]);
        assert_eq!(arr.location(), Some(A), "at {secs}");
    }
}

/// J1: only two known systems in a row are a jump. Which one the character
/// came from isn't known, and ESI is the source by then (C5).
#[test]
fn an_unusable_name_between_two_systems_leaves_no_jump() {
    let mut arr = arr_in_a();
    assert_eq!(arr.hear(logged(10, Place::Unusable), at(10)), vec![]);
    assert_eq!(arr.location(), Some(A));
    assert_eq!(arr.hear(logged(20, Place::System(B)), at(20)), vec![]);
    assert_eq!(arr.location(), Some(A));
}

/// S30 (J4): it died in Abyssal deadspace, or left it elsewhere.
#[test]
fn another_system_after_unknown_is_like_a_respawn() {
    let mut arr = arr_in_a();
    arr.hear(logged(10, Place::Unknown), at(10));
    assert_eq!(arr.location(), Some(A), "shown where it was");

    let heard = arr.hear(logged(20, Place::System(B)), at(20));
    assert_eq!(heard, vec![Outcome::Respawned { to: B }]);
    assert_eq!(arr.location(), Some(B));
    let heard = arr.hear(logged(30, Place::System(C)), at(30));
    assert_eq!(heard, jump(B, C, 30), "the next one is a jump again");
}

/// J2: a client that starts in Abyssal deadspace names no system at first.
/// The first one it does name is the starting point.
#[test]
fn a_new_file_that_starts_with_unknown_has_its_starting_point_after_that() {
    let mut arr = arr_in_a();
    arr.hear(logged_in(10, Place::Unknown), at(10));
    arr.hear(logged(15, Place::Unknown), at(15));
    assert_eq!(arr.hear(logged(20, Place::System(B)), at(20)), vec![]);
    assert_eq!(arr.location(), Some(B));
}

/// S32 (J5): nothing is held. The map leaves a jump between stargate
/// neighbours out by itself.
#[test]
fn a_change_to_a_stargate_neighbour_is_a_jump_at_once() {
    let mut arr = JumpSource::default();
    arr.hear(already_logged(0, Place::System(K)), at(0));
    let heard = arr.hear(logged(10, Place::System(G)), at(10));
    assert_eq!(heard, jump(K, G, 10));
    assert_eq!(arr.location(), Some(G));
}

/// S29 (J4): the client names the system again after Abyssal deadspace.
#[test]
fn the_same_system_after_unknown_is_no_change() {
    let mut arr = arr_in_a();
    arr.hear(logged(10, Place::Unknown), at(10));
    assert_eq!(arr.hear(logged(700, Place::System(A)), at(700)), vec![]);
    assert_eq!(arr.location(), Some(A));
}

/// #61: when an expired login is renewed, ESI's last answer is out of date.
/// The log went on meanwhile (J6).
#[test]
fn a_renewed_login_forgets_what_esi_said_and_not_what_the_log_did() {
    let mut arr = arr_in_a();
    arr.forget_esi();
    assert_eq!(arr.location(), None, "only ESI had named a current system");
    assert_eq!(
        arr.hear(logged(10, Place::System(B)), at(10)),
        jump(A, B, 10)
    );

    arr.forget_esi();
    assert_eq!(arr.location(), Some(B));
    assert_eq!(
        arr.hear(logged(20, Place::System(C)), at(20)),
        jump(B, C, 20)
    );
}
