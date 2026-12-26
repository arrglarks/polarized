//! Logs that an EVE client wrote, not [`FakeLog`]: one English, one German.
//! `scripts/clean-local-log.mjs` took out the other players' lines and
//! changed the character's name, its ID and the times. The rest is byte for
//! byte the client's. S and rule numbers are those of #541.
//!
//! [`FakeLog`]: polarized_eve_logs::fake::FakeLog

use std::fs;
use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use polarized_core::SystemId;
use polarized_eve_logs::{Arrival, LineKind, LogNews, Place};

use crate::logs::reader_of;

/// The ID that the cleaning script gives every character.
const PILOT: u64 = 9_999_999_999;

const JITA: SystemId = SystemId(30000142);
const NIYABAINEN: SystemId = SystemId(30000143);
const PERIMETER: SystemId = SystemId(30000144);
const MAURASI: SystemId = SystemId(30000140);

/// 2026-01-01 12:00:00 UTC, when every cleaned session starts, and `secs`
/// later.
fn at(secs: u64) -> SystemTime {
    UNIX_EPOCH + Duration::from_secs(1_767_268_800 + secs)
}

/// Checks that the log `name` tells of `arrivals`, and of nothing else, when
/// it appears while Polarized runs.
fn assert_tells(name: &str, arrivals: &[(u64, SystemId)]) {
    let logs = tempfile::tempdir().unwrap();
    let chatlogs = logs.path().join("Chatlogs");
    fs::create_dir(&chatlogs).unwrap();
    let mut reader = reader_of(logs.path());
    assert_eq!(reader.read(&[PILOT], at(0)), vec![], "no file yet");

    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let log = fs::read(fixtures.join(name)).unwrap();
    fs::write(chatlogs.join(name), log).unwrap();

    let expected: Vec<_> = (arrivals.iter().enumerate())
        .map(|(i, &(secs, system))| {
            let arrival = Arrival {
                place: Place::System(system),
                at: at(secs),
                kind: if i == 0 {
                    LineKind::StartsFile
                } else {
                    LineKind::Next
                },
            };
            (PILOT, LogNews::Arrived(arrival))
        })
        .collect();
    let last = arrivals.last().unwrap().0;
    assert_eq!(reader.read(&[PILOT], at(last + 1)), expected);
}

/// S10 (R5).
#[test]
fn every_arrival_in_a_real_english_log_is_found() {
    assert_tells(
        "Local_20260101_120000_9999999999.txt",
        &[
            (3, JITA),
            (5197, NIYABAINEN),
            (5236, PERIMETER),
            (5260, MAURASI),
            (5302, JITA),
        ],
    );
}

/// S10 (R5).
#[test]
fn every_arrival_in_a_real_german_log_is_found() {
    assert_tells(
        "Lokal_20260101_120000_9999999999.txt",
        &[
            (3, JITA),
            (58, NIYABAINEN),
            (96, PERIMETER),
            (121, MAURASI),
            (168, JITA),
        ],
    );
}
