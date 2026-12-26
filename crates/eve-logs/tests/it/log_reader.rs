//! The log reader: a folder of files goes in, and what it tells about each
//! character comes out. S and rule numbers are those of #541.
//!
//! The first test spells a whole file out. The others write theirs with
//! [`FakeLog`], which that test checks against the same text.

use std::fs;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use polarized_core::SystemId;
use polarized_eve_logs::fake::{FakeLog, utf16};
use polarized_eve_logs::{Arrival, LineKind, LogNews, LogReader, Place};

use crate::common::{A, ARR, B, C};

/// 2026-08-27 19:25:20 UTC, and `secs` later.
fn at(secs: u64) -> SystemTime {
    UNIX_EPOCH + Duration::from_secs(1_787_858_720 + secs)
}

/// What an English client writes from Arr's login in J123555 to a jump into
/// J105443, with an invented player's line between them.
const SESSION: &str = "\u{feff}\r\n\r\n\n\n        \
---------------------------------------------------------------\n\n          \
Channel ID:      local\n          \
Channel Name:    Local\n          \
Listener:        Arr Glarks\n          \
Session started: 2026.08.27 19:25:20\n        \
---------------------------------------------------------------\n\n\
\u{feff}[ 2026.08.27 19:25:21 ] EVE System > Channel changed to Local : J123555\r\n\
\u{feff}[ 2026.08.27 19:25:40 ] Zed Zapper > o7\r\n\
\u{feff}[ 2026.08.27 19:26:20 ] EVE System > Channel changed to Local : J105443\r\n";

/// Not [`utf16`], which writes what the fake log is checked against.
fn in_utf16(text: &str) -> Vec<u8> {
    text.encode_utf16().flat_map(u16::to_le_bytes).collect()
}

fn arrived(secs: u64, system: SystemId, kind: LineKind) -> LogNews {
    LogNews::Arrived(Arrival {
        place: Place::System(system),
        at: at(secs),
        kind,
    })
}

/// What `reader` tells about Arr at `secs`.
fn read(reader: &mut LogReader, secs: u64) -> Vec<LogNews> {
    let told = reader.read(&[ARR], at(secs));
    told.into_iter()
        .map(|(id, news)| {
            assert_eq!(id, ARR);
            news
        })
        .collect()
}

/// R3–R6: a file that appears while Polarized runs, byte for byte as the
/// client writes it.
#[test]
fn arrivals_are_read_from_a_local_file() {
    let logs = tempfile::tempdir().unwrap();
    let mut reader = LogReader::new(vec![logs.path().into()]);
    let chatlogs = logs.path().join("Chatlogs");
    fs::create_dir(&chatlogs).unwrap();
    assert_eq!(read(&mut reader, 0), vec![], "no file yet");

    let file = chatlogs.join("Local_20260827_192520_2112625428.txt");
    fs::write(file, in_utf16(SESSION)).unwrap();

    assert_eq!(
        read(&mut reader, 90),
        vec![
            arrived(1, A, LineKind::StartsFile),
            arrived(60, B, LineKind::Next),
        ]
    );
    assert_eq!(read(&mut reader, 91), vec![], "each line once");
}

#[test]
fn the_fake_log_writes_what_a_client_does() {
    let logs = tempfile::tempdir().unwrap();
    let log = FakeLog::start(logs.path(), ARR, "Arr Glarks", at(0));
    log.arrive(at(1), "J123555");
    log.line(at(20), "Zed Zapper", "o7");
    log.arrive(at(60), "J105443");

    let file = "Chatlogs/Local_20260827_192520_2112625428.txt";
    assert_eq!(log.path(), logs.path().join(file));
    assert_eq!(fs::read(log.path()).unwrap(), in_utf16(SESSION));
}

/// J2: of what was there when Polarized began to look, only the last arrival
/// counts.
#[test]
fn an_old_file_gives_its_last_arrival_and_then_what_is_added() {
    let logs = tempfile::tempdir().unwrap();
    let log = FakeLog::start(logs.path(), ARR, "Arr Glarks", at(0));
    log.arrive(at(1), "J123555");
    log.arrive(at(60), "J105443");
    log.line(at(61), "Zed Zapper", "o7");

    let mut reader = LogReader::new(vec![logs.path().into()]);
    assert_eq!(read(&mut reader, 3600), vec![arrived(60, B, LineKind::Old)]);

    log.arrive(at(3601), "J214534");
    assert_eq!(
        read(&mut reader, 3601),
        vec![arrived(3601, C, LineKind::Next)]
    );
}

/// J2: a file without an arrival yet is one the client has just started.
#[test]
fn the_first_arrival_starts_a_file_even_if_the_file_was_there_before() {
    let logs = tempfile::tempdir().unwrap();
    let log = FakeLog::start(logs.path(), ARR, "Arr Glarks", at(0));
    let mut reader = LogReader::new(vec![logs.path().into()]);
    assert_eq!(read(&mut reader, 0), vec![]);

    log.arrive(at(1), "J123555");
    assert_eq!(
        read(&mut reader, 1),
        vec![arrived(1, A, LineKind::StartsFile)]
    );
}

/// N3: such as in a language that isn't known. The client writes to the file,
/// so it is current.
#[test]
fn a_new_file_in_which_nothing_is_recognised_is_told_once() {
    let logs = tempfile::tempdir().unwrap();
    fs::create_dir(logs.path().join("Chatlogs")).unwrap();
    let mut reader = LogReader::new(vec![logs.path().into()]);
    read(&mut reader, 0);

    let log = FakeLog::start(logs.path(), ARR, "Arr Glarks", at(1));
    log.line(
        at(1),
        "Sistema di EVE",
        "Canale cambiato in Locale : J123555",
    );
    assert_eq!(read(&mut reader, 5), vec![LogNews::NothingRecognised]);
    log.line(
        at(6),
        "Sistema di EVE",
        "Canale cambiato in Locale : J105443",
    );
    assert_eq!(read(&mut reader, 6), vec![]);

    log.arrive(at(7), "J214534");
    let first = arrived(7, C, LineKind::StartsFile);
    assert_eq!(read(&mut reader, 7), vec![first]);
    log.line(at(8), "Zed Zapper", "o7");
    assert_eq!(read(&mut reader, 8), vec![], "one was recognised");
}

/// N3: a file from before says nothing about the client until it is written
/// to.
#[test]
fn an_old_file_in_which_nothing_is_recognised_is_told_once_it_is_written_to() {
    let logs = tempfile::tempdir().unwrap();
    let log = FakeLog::start(logs.path(), ARR, "Arr Glarks", at(0));
    log.line(
        at(1),
        "Sistema di EVE",
        "Canale cambiato in Locale : J123555",
    );
    let mut reader = LogReader::new(vec![logs.path().into()]);
    assert_eq!(read(&mut reader, 3600), vec![]);
    assert_eq!(read(&mut reader, 3601), vec![]);

    log.line(
        at(3602),
        "Sistema di EVE",
        "Canale cambiato in Locale : J105443",
    );
    assert_eq!(read(&mut reader, 3602), vec![LogNews::NothingRecognised]);
    log.line(at(3603), "Zed Zapper", "o7");
    assert_eq!(read(&mut reader, 3603), vec![]);
}

/// S16: the client starts a file at each login. The old one is read to its
/// end first.
#[test]
fn a_newer_file_is_followed_once_the_old_one_is_read() {
    let logs = tempfile::tempdir().unwrap();
    let old = FakeLog::start(logs.path(), ARR, "Arr Glarks", at(0));
    old.arrive(at(1), "J123555");
    let mut reader = LogReader::new(vec![logs.path().into()]);
    read(&mut reader, 5);

    old.arrive(at(6), "J105443");
    let new = FakeLog::start(logs.path(), ARR, "Arr Glarks", at(8));
    new.arrive(at(9), "J214534");
    assert_eq!(
        read(&mut reader, 10),
        vec![
            arrived(6, B, LineKind::Next),
            arrived(9, C, LineKind::StartsFile),
        ]
    );
}

/// R4: the client starts a file for every channel, and it can be newer.
#[test]
fn another_channels_file_is_not_the_characters_log() {
    let logs = tempfile::tempdir().unwrap();
    let local = FakeLog::start(logs.path(), ARR, "Arr Glarks", at(0));
    local.arrive(at(1), "J123555");
    let fleet = FakeLog::start_channel(
        logs.path(),
        ARR,
        "Arr Glarks",
        at(2),
        "Fleet",
        "fleet_12345678901234",
    );
    fleet.arrive(at(3), "J105443");

    let mut reader = LogReader::new(vec![logs.path().into()]);
    assert_eq!(read(&mut reader, 5), vec![arrived(1, A, LineKind::Old)]);
}

/// R5: the client can be caught halfway through a line.
#[test]
fn a_line_counts_once_it_is_complete() {
    let logs = tempfile::tempdir().unwrap();
    let log = FakeLog::start(logs.path(), ARR, "Arr Glarks", at(0));
    log.arrive(at(1), "J123555");
    let mut reader = LogReader::new(vec![logs.path().into()]);
    read(&mut reader, 2);

    let line =
        "\u{feff}[ 2026.08.27 19:25:30 ] EVE System > Channel changed to Local : J105443\r\n";
    let line = utf16(line);
    log.write(&line[..101]);
    assert_eq!(read(&mut reader, 10), vec![]);
    log.write(&line[101..]);
    assert_eq!(read(&mut reader, 11), vec![arrived(10, B, LineKind::Next)]);
}

/// J2: what is in a folder that appears later may be old. Until then the log
/// can't be read (N3): nobody gives a folder where there was none.
#[test]
fn a_folder_that_appears_later_is_read_from_its_end() {
    let logs = tempfile::tempdir().unwrap();
    let mut reader = LogReader::new(vec![logs.path().into()]);
    let trouble = vec![LogNews::Trouble];
    assert_eq!(read(&mut reader, 0), trouble, "no Chatlogs folder");

    let log = FakeLog::start(logs.path(), ARR, "Arr Glarks", at(0));
    log.arrive(at(1), "J123555");
    log.arrive(at(60), "J105443");
    let old = arrived(60, B, LineKind::Old);
    assert_eq!(read(&mut reader, 90), vec![LogNews::TroubleOver, old]);
}

/// R3, and each character has a log of its own.
#[test]
fn each_character_asked_for_is_followed_in_its_own_file() {
    const BEE: u64 = 2112625429;
    let logs = tempfile::tempdir().unwrap();
    let chatlogs = logs.path().join("Chatlogs");
    fs::create_dir(&chatlogs).unwrap();
    let mut reader = LogReader::new(vec![logs.path().into()]);
    assert_eq!(reader.read(&[ARR], at(0)), vec![]);

    let bee = FakeLog::start(logs.path(), BEE, "Bee Pilot", at(1));
    bee.arrive(at(2), "J105443");
    let arr = FakeLog::start(logs.path(), ARR, "Arr Glarks", at(1));
    arr.arrive(at(2), "J123555");
    let of_arr = (ARR, arrived(2, A, LineKind::StartsFile));
    assert_eq!(reader.read(&[ARR], at(5)), vec![of_arr]);

    // Bee logs in to Polarized: its file was there before.
    let of_bee = (BEE, arrived(2, B, LineKind::Old));
    assert_eq!(reader.read(&[ARR, BEE], at(6)), vec![of_bee]);
}
