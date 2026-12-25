//! The developer tool that replays a whole log folder and prints counts
//! (#558). S and rule numbers are those of #541.

use std::fs;
use std::path::Path;
use std::process::{Command, Output};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use polarized_eve_logs::fake::{FakeFiles, FakeLog};
use polarized_eve_logs::replay::{Counts, replay};

use crate::common::ARR;

const BEE: u64 = 2112625429;

/// 2026-08-27 19:25:20 UTC, and `secs` later.
fn at(secs: u64) -> SystemTime {
    UNIX_EPOCH + Duration::from_secs(1_787_858_720 + secs)
}

/// Runs the tool as a developer does, on `args`.
fn replay_logs(args: &[&Path]) -> Output {
    (Command::new(env!("CARGO_BIN_EXE_replay-logs")).args(args))
        .output()
        .expect("the tool runs")
}

/// Every file in `logs` with its content and when it was last written.
fn files_in(logs: &Path) -> Vec<(String, Vec<u8>, SystemTime)> {
    let mut files: Vec<_> = fs::read_dir(logs.join("Chatlogs"))
        .unwrap()
        .map(|file| {
            let file = file.unwrap();
            let name = file.file_name().into_string().unwrap();
            let written = fs::metadata(file.path()).unwrap().modified().unwrap();
            (name, fs::read(file.path()).unwrap(), written)
        })
        .collect();
    files.sort();
    files
}

/// Every session of every character counts, not just the end of the newest
/// file, which is all that the app would read of these.
#[test]
fn a_whole_folder_gives_only_counts() {
    let logs = tempfile::tempdir().unwrap();
    let arr = FakeLog::start(logs.path(), ARR, "Arr Glarks", at(0));
    arr.arrive(at(1), "J123555");
    arr.arrive(at(60), "J105443"); // jump 1
    arr.line(at(70), "Zed Zapper", "Channel changed to Local : Amarr");
    arr.line(at(80), "EVE System", "Connection to chat server lost");
    arr.line(at(80), "EVE System", "Reconnected to chat server");
    arr.arrive(at(120), "Jita"); // jump 2, held until 30 s have passed
    arr.arrive(at(300), "Perimeter"); // jump 3, through a stargate
    arr.line(at(310), "EVE System", "Welcome to Zed's channel");

    // A login elsewhere is no jump.
    let arr = FakeLog::start(logs.path(), ARR, "Arr Glarks", at(5000));
    arr.arrive(at(5001), "J214534");
    arr.arrive(at(5060), "J105443"); // jump 4
    arr.arrive(at(5063), "J214534"); // 3 s later

    // Started in the same second, as the client does for every channel.
    let fleet = "fleet_12345678901234";
    let fleet = FakeLog::start_channel(logs.path(), ARR, "Arr Glarks", at(5000), "Fleet", fleet);
    fleet.arrive(at(5100), "J123555");

    let bee = FakeLog::start(logs.path(), BEE, "Bee Pilot", at(10));
    bee.arrive(at(11), "J123555");
    bee.arrive(at(500), "J105443"); // jump 5
    bee.arrive(at(600), "Nowhere Known");
    let bee = FakeLog::start(logs.path(), BEE, "Bee Pilot", at(6000));
    bee.arrive(at(6001), "J123555");
    bee.arrive(at(6100), "Jita"); // jump 6, held when the log ends
    let before = files_in(logs.path());

    let output = replay_logs(&[logs.path()]);

    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        "\
Local logs replayed:         4
Jumps:                       6
Unrecognised client lines:   1
Names that match no system:  1
Changes less than 5 s apart: 1
Files that can't be read:    0
"
    );
    assert_eq!(String::from_utf8(output.stderr).unwrap(), "");
    assert!(output.status.success());
    assert_eq!(files_in(logs.path()), before, "nothing is changed");
}

/// C4 and C7: a change too soon after the last is no jump, nor are those
/// after it until the log has been quiet for 30 s.
#[test]
fn changes_too_close_together_cost_the_next_jump_too() {
    let logs = tempfile::tempdir().unwrap();
    let arr = FakeLog::start(logs.path(), ARR, "Arr Glarks", at(0));
    arr.arrive(at(1), "J123555");
    arr.arrive(at(3), "J105443"); // jump 1: a login isn't a change
    arr.arrive(at(8), "J214534"); // jump 2, exactly 5 s later
    arr.arrive(at(12), "J105443"); // too close
    arr.arrive(at(16), "J214534"); // too close
    arr.arrive(at(100), "J123555"); // lost: ESI is the source
    arr.arrive(at(130), "J105443"); // jump 3

    let counts = replay(logs.path(), Arc::new(FakeFiles::default())).unwrap();
    let expected = Counts {
        logs: 1,
        jumps: 3,
        flapping_changes: 2,
        ..Counts::default()
    };
    assert_eq!(counts, expected);
}

/// J4, X1: the way back from Abyssal deadspace is no jump, but nothing tells
/// a respawn from a jump while ESI is silent.
#[test]
fn only_what_the_jump_source_calls_a_jump_counts() {
    let logs = tempfile::tempdir().unwrap();
    let arr = FakeLog::start(logs.path(), ARR, "Arr Glarks", at(0));
    arr.arrive(at(1), "Amarr");
    arr.arrive(at(100), "Unknown");
    arr.arrive(at(900), "Amarr");
    arr.arrive(at(1000), "Unknown");
    arr.arrive(at(1900), "Jita");
    arr.arrive(at(2000), "Amarr"); // jump 1, a respawn for all we know

    let counts = replay(logs.path(), Arc::new(FakeFiles::default())).unwrap();
    let expected = Counts {
        logs: 1,
        jumps: 1,
        ..Counts::default()
    };
    assert_eq!(counts, expected);
}

/// A file that can't be read is left out and counted, and the rest of the
/// folder still is replayed. One kept online only is never opened (R3).
#[test]
fn files_that_cannot_be_read_are_counted() {
    let logs = tempfile::tempdir().unwrap();
    let files = Arc::new(FakeFiles::default());
    let session = |started| {
        let arr = FakeLog::start(logs.path(), ARR, "Arr Glarks", at(started));
        arr.arrive(at(started + 1), "J123555");
        arr.arrive(at(started + 60), "J105443");
        arr
    };
    session(0);
    files.lock(session(1000).path());
    let online = session(2000);
    files.keep_online_only(online.path());
    session(3000);
    files.lock(session(4000).path());

    let counts = replay(logs.path(), files.clone()).unwrap();
    let expected = Counts {
        logs: 2,
        jumps: 2,
        unreadable_files: 3,
        ..Counts::default()
    };
    assert_eq!(counts, expected);
    assert_eq!(files.reads(online.path()), Vec::<u64>::new());
}

/// V1: what goes wrong is told without the folder's name.
#[test]
fn errors_name_nothing() {
    let logs = tempfile::tempdir().unwrap();
    let home = logs.path().join("Zed Zapper");
    fs::create_dir(&home).unwrap();
    let home = home.as_path();
    for (args, told) in [
        (
            &[home][..],
            "error: there is no Chatlogs folder in that folder\n",
        ),
        (
            &[home, home][..],
            "usage: replay-logs <EVE's logs folder>\n",
        ),
        (&[][..], "usage: replay-logs <EVE's logs folder>\n"),
    ] {
        let output = replay_logs(args);
        assert!(!output.status.success());
        assert_eq!(String::from_utf8(output.stderr).unwrap(), told);
        assert_eq!(String::from_utf8(output.stdout).unwrap(), "");
    }
}
