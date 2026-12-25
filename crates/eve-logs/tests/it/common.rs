//! What a character's jump source hears, for the tests of the jump source by
//! itself.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use polarized_core::SystemId;
use polarized_esi::{Jump, LocationAnswer, ShipAnswer};
use polarized_eve_logs::{Arrival, Input, JumpSource, LineKind, LogNews, Place};

pub const ARR: u64 = 2112625428;
/// J-space systems.
pub const A: SystemId = SystemId(31000709);
pub const B: SystemId = SystemId(31000007);
pub const C: SystemId = SystemId(31000100);
/// In known space, with no stargate between them: Amarr and Jita.
pub const K: SystemId = SystemId(30002187);
pub const L: SystemId = SystemId(30000142);
/// A stargate neighbour of K: Ashab.
pub const G: SystemId = SystemId(30003491);

/// `secs` into the test.
pub fn at(secs: u64) -> SystemTime {
    UNIX_EPOCH + Duration::from_secs(1_800_000_000 + secs)
}

/// Arr, whose log is the jump source, in A by its log and by ESI.
pub fn arr_in_a() -> JumpSource {
    let mut arr = JumpSource::default();
    arr.hear(already_logged(0, Place::System(A)), at(0));
    arr.hear(Input::EsiAnswer(in_space(0, A)), at(0));
    arr
}

/// ESI's answer, asked at `secs`, that Arr is in space in `system`.
pub fn in_space(secs: u64, system: SystemId) -> LocationAnswer {
    LocationAnswer {
        character_id: ARR,
        asked_at: at(secs),
        solar_system_id: system.0,
        docked: false,
        ship: None,
    }
}

/// ESI's answer, asked at `secs`, that Arr is docked in `system`, without a
/// ship.
pub fn docked(secs: u64, system: SystemId) -> LocationAnswer {
    LocationAnswer {
        docked: true,
        ..in_space(secs, system)
    }
}

/// The ship `type_id`, asked for at `secs`.
pub fn ship(secs: u64, type_id: u32) -> Option<ShipAnswer> {
    Some(ShipAnswer {
        asked_at: at(secs),
        type_id,
    })
}

/// The change of system from `from` to `to` that ESI saw at `secs`.
pub fn esi_jump(secs: u64, from: SystemId, to: SystemId, respawned: bool) -> Input {
    Input::EsiJump(Jump {
        character_id: ARR,
        from: from.0,
        to: to.0,
        respawned,
        seen_at: at(secs),
    })
}

/// A line of Arr's log, stamped at `secs`, that names `place` and comes
/// after another arrival in the same file.
pub fn logged(secs: u64, place: Place) -> Input {
    logged_as(LineKind::Next, secs, place)
}

/// The last arrival that was in the log when Polarized began to follow it.
pub fn already_logged(secs: u64, place: Place) -> Input {
    logged_as(LineKind::Old, secs, place)
}

/// The first arrival of a new file.
pub fn logged_in(secs: u64, place: Place) -> Input {
    logged_as(LineKind::StartsFile, secs, place)
}

fn logged_as(kind: LineKind, secs: u64, place: Place) -> Input {
    Input::Log(LogNews::Arrived(Arrival {
        place,
        at: at(secs),
        kind,
    }))
}
