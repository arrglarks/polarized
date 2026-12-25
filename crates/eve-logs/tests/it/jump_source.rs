//! The jump source of a character without a Local chat log: what ESI answers
//! and when goes in, and what became of the character comes out. S and rule
//! numbers are those of #541.

use polarized_esi::{LocationAnswer, ShipAnswer};
use polarized_eve_logs::{EsiReason, Input, JumpSource, Outcome, Source};

use crate::common::{A, B, K, at, esi_jump, in_space};

const CAPSULE: u32 = 670;

/// S69: a jump ESI sees is a jump at once, at the time it was seen.
#[test]
fn a_jump_esi_sees_is_a_jump() {
    let mut arr = JumpSource::default();
    arr.hear(Input::EsiAnswer(in_space(0, A)), at(0));

    let answered = arr.hear(Input::EsiAnswer(in_space(5, B)), at(5));
    assert_eq!(answered, vec![], "the jump itself comes on its own");
    assert_eq!(
        arr.hear(esi_jump(5, A, B, false), at(5)),
        vec![Outcome::Jumped {
            from: A,
            to: B,
            at: at(5)
        }]
    );
    assert_eq!(arr.location(), Some(B));
}

/// S69: ESI has settled that it was a respawn.
#[test]
fn a_respawn_esi_sees_is_no_jump() {
    let mut arr = JumpSource::default();
    arr.hear(Input::EsiAnswer(in_space(0, A)), at(0));
    let clone = LocationAnswer {
        docked: true,
        ship: Some(ShipAnswer {
            asked_at: at(5),
            type_id: CAPSULE,
        }),
        ..in_space(5, K)
    };
    arr.hear(Input::EsiAnswer(clone), at(5));

    assert_eq!(
        arr.hear(esi_jump(5, A, K, true), at(5)),
        vec![Outcome::Respawned { to: K }]
    );
    assert_eq!(arr.location(), Some(K));
}

/// S69: a system named for the first time, or after a gap in polling, comes
/// without a jump. It is only a new starting point.
#[test]
fn a_new_system_esi_reports_no_jump_to_is_a_move() {
    let mut arr = JumpSource::default();
    assert_eq!(arr.location(), None, "nothing heard yet");

    assert_eq!(arr.hear(Input::EsiAnswer(in_space(0, A)), at(0)), vec![]);
    assert_eq!(arr.location(), Some(A));

    assert_eq!(arr.hear(Input::EsiAnswer(in_space(60, B)), at(60)), vec![]);
    assert_eq!(arr.location(), Some(B));
}

/// S69: a docked arrival waits for a ship answer. The character is there
/// meanwhile, and the jump comes with the answer, even once it has moved on,
/// at the time it was seen.
#[test]
fn a_jump_that_waited_for_the_ship_does_not_move_the_character_back() {
    let mut arr = JumpSource::default();
    arr.hear(Input::EsiAnswer(in_space(0, A)), at(0));
    let arrival = LocationAnswer {
        docked: true,
        ..in_space(5, K)
    };
    assert_eq!(arr.hear(Input::EsiAnswer(arrival), at(5)), vec![]);
    assert_eq!(arr.location(), Some(K));

    // One poll: the ship's answer, then the location, undocked in B.
    arr.hear(Input::EsiAnswer(in_space(9, B)), at(9));
    assert_eq!(
        arr.hear(esi_jump(5, A, K, false), at(9)),
        vec![Outcome::Jumped {
            from: A,
            to: K,
            at: at(5)
        }]
    );
    assert_eq!(arr.location(), Some(B));
}

/// S69: with no Local chat log ESI is the source, whatever it says.
#[test]
fn without_a_log_esi_is_the_source() {
    let mut arr = JumpSource::default();
    assert_eq!(arr.source(), Source::Esi(EsiReason::NoLog));

    arr.hear(Input::EsiAnswer(in_space(0, A)), at(0));
    arr.hear(Input::EsiAnswer(in_space(5, B)), at(5));
    arr.hear(esi_jump(5, A, B, false), at(5));
    assert_eq!(arr.source(), Source::Esi(EsiReason::NoLog));
}
