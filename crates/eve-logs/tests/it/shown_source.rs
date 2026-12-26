//! What a user is told that a character's jumps come from (N3 of #541). S, X
//! and rule numbers are those of #541.
//!
//! What it depends on besides the jump source itself, such as whether the
//! character is online, is tested with the app.

use polarized_core::SystemId;
use polarized_eve_logs::{EsiReason, Input, JumpSource, LogNews, Outcome, Place, Source};

use crate::common::{
    A, B, C, K, already_logged, answer, arr_in_a, at, esi_jump, held, in_space, jumped, log,
    logged_in, wait,
};

/// Arr, whose log had ended in `system` when Polarized began to follow it.
fn arr_with_an_old_log(system: SystemId) -> JumpSource {
    let mut arr = JumpSource::default();
    arr.hear(already_logged(0, Place::System(system)), at(0));
    arr
}

/// ESI sees Arr undocked in `to` at `secs`, without a gap since it was in
/// `from`.
fn esi_sees(arr: &mut JumpSource, secs: u64, from: SystemId, to: SystemId) -> Vec<Outcome> {
    let mut heard = answer(arr, secs, in_space(secs, to));
    heard.extend(arr.hear(esi_jump(secs, from, to, false), at(secs)));
    heard
}

/// S109: ESI is behind it from the jump on.
#[test]
fn a_log_that_matches_esi_or_has_recorded_a_jump_is_shown() {
    let mut arr = arr_in_a();
    assert_eq!(arr.shown_source(), Source::Log);
    assert_eq!(log(&mut arr, 10, B), vec![jumped(A, B, 10)]);
    assert_eq!(arr.shown_source(), Source::Log);
}

/// The client has written it just now, whatever it turns out to be.
#[test]
fn a_held_jump_shows_that_the_log_is_current() {
    let mut arr = arr_in_a();
    assert_eq!(log(&mut arr, 10, K), vec![held(A, K)]);
    assert_eq!(arr.shown_source(), Source::Log);
}

/// N3: nothing shows yet that EVE runs here, though ESI gets 30 s to agree
/// with the log (C2).
#[test]
fn an_old_log_that_does_not_match_esi_is_no_current_one() {
    let mut arr = arr_with_an_old_log(B);
    answer(&mut arr, 1, in_space(1, A));
    assert_eq!(arr.source(), Source::Log);
    assert_eq!(arr.shown_source(), Source::Esi(EsiReason::NoLog));

    answer(&mut arr, 25, in_space(25, A));
    wait(&mut arr, 30);
    assert_eq!(arr.source(), Source::Esi(EsiReason::NoLog));
    assert_eq!(arr.shown_source(), Source::Esi(EsiReason::NoLog));
}

/// N3: a new file isn't old, but it counts no sooner either. ESI usually
/// names its system within seconds.
#[test]
fn a_new_file_counts_once_esi_names_its_system() {
    let mut arr = JumpSource::default();
    answer(&mut arr, 0, in_space(0, A));
    arr.hear(logged_in(10, Place::System(B)), at(10));
    assert_eq!(arr.source(), Source::Log);
    assert_eq!(arr.shown_source(), Source::Esi(EsiReason::Mismatch));
    answer(&mut arr, 15, in_space(15, B));
    assert_eq!(arr.shown_source(), Source::Log);
}

/// N3: it has recorded a jump since Polarized started, whatever happened to
/// it since then.
#[test]
fn a_recorded_jump_counts_through_every_change_of_source() {
    let mut arr = arr_in_a();
    log(&mut arr, 10, B);
    // C2.
    answer(&mut arr, 35, in_space(35, A));
    wait(&mut arr, 40);
    assert_eq!(arr.shown_source(), Source::Esi(EsiReason::Mismatch));
    // C7: the client was started again, and ESI is behind.
    arr.hear(logged_in(50, Place::System(C)), at(50));
    assert_eq!(arr.shown_source(), Source::Log);

    // F4: switched off and on again.
    arr.hear(Input::Log(LogNews::Gone), at(60));
    assert_eq!(arr.shown_source(), Source::Esi(EsiReason::NoLog));
    arr.hear(already_logged(50, Place::System(C)), at(70));
    assert_eq!(arr.shown_source(), Source::Log);
}

/// S110 (X11): accepted. The log is old, but ends where Arr is parked, so
/// nothing tells it from a current one until its first jump, made on another
/// computer. That is mapped 10 s after ESI sees it.
#[test]
fn accepted_an_old_log_that_ends_where_the_character_is_shows_as_logs() {
    let mut arr = arr_with_an_old_log(A);
    for secs in [0, 100, 200] {
        answer(&mut arr, secs, in_space(secs, A));
        assert_eq!(arr.shown_source(), Source::Log);
    }

    assert_eq!(esi_sees(&mut arr, 300, A, B), vec![]);
    let no_log = Source::Esi(EsiReason::NoLog);
    assert_eq!(arr.shown_source(), no_log);
    assert_eq!(wait(&mut arr, 309), vec![]);
    assert_eq!(wait(&mut arr, 310), vec![jumped(A, B, 300)]);
    assert_eq!(arr.shown_source(), no_log);
}

/// Arr's Local file is written to at `secs`, and nothing in it so far is an
/// arrival.
fn nothing_recognised(arr: &mut JumpSource, secs: u64) {
    arr.hear(Input::Log(LogNews::NothingRecognised), at(secs));
}

/// S111: until then it may be that the character hasn't moved.
#[test]
fn a_file_without_an_arrival_is_the_reason_once_esi_has_seen_a_jump() {
    let mut arr = JumpSource::default();
    answer(&mut arr, 0, in_space(0, A));
    nothing_recognised(&mut arr, 5);
    wait(&mut arr, 100);
    assert_eq!(arr.shown_source(), Source::Esi(EsiReason::NoLog));

    assert_eq!(esi_sees(&mut arr, 110, A, B), vec![jumped(A, B, 110)]);
    assert_eq!(arr.shown_source(), Source::Esi(EsiReason::NotUnderstood));

    // Its first arrival after all.
    arr.hear(logged_in(120, Place::System(B)), at(120));
    assert_eq!(arr.shown_source(), Source::Log);
}

/// N3: Arr's client was started again in another language, so the log from
/// before is still the jump source.
#[test]
fn a_new_file_without_an_arrival_is_the_reason_for_the_jump_it_misses() {
    let mut arr = arr_in_a();
    log(&mut arr, 10, B);
    answer(&mut arr, 12, in_space(12, B));
    nothing_recognised(&mut arr, 60);
    assert_eq!(esi_sees(&mut arr, 100, B, C), vec![]);
    assert_eq!(wait(&mut arr, 110), vec![jumped(B, C, 100)]);
    assert_eq!(arr.shown_source(), Source::Esi(EsiReason::NotUnderstood));
}

/// N3: the client may only just have started the file.
#[test]
fn a_jump_from_before_the_file_was_written_to_says_nothing_about_it() {
    let mut arr = JumpSource::default();
    answer(&mut arr, 0, in_space(0, A));
    answer(&mut arr, 10, in_space(10, B));
    nothing_recognised(&mut arr, 11);
    assert_eq!(
        arr.hear(esi_jump(10, A, B, false), at(12)),
        vec![jumped(A, B, 10)]
    );
    assert_eq!(arr.shown_source(), Source::Esi(EsiReason::NoLog));

    let mut arr = arr_in_a();
    log(&mut arr, 10, B);
    answer(&mut arr, 12, in_space(12, B));
    esi_sees(&mut arr, 100, B, C);
    nothing_recognised(&mut arr, 101);
    wait(&mut arr, 110);
    assert_eq!(arr.shown_source(), Source::Esi(EsiReason::MissedJump));
}

/// N3: what can't be read can't be understood either, but that is the
/// smaller part of it.
#[test]
fn a_file_that_cannot_be_read_stays_the_reason_through_a_jump() {
    let mut arr = JumpSource::default();
    answer(&mut arr, 0, in_space(0, A));
    nothing_recognised(&mut arr, 5);
    arr.hear(Input::Log(LogNews::Trouble), at(10));
    esi_sees(&mut arr, 30, A, B);
    assert_eq!(arr.shown_source(), Source::Esi(EsiReason::Unreadable));
}
