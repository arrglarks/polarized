//! The log reader beside a program that has the log open, on the real file
//! system: the parts that differ from one operating system to another. S and
//! rule numbers are those of #541.

use std::env;
use std::fs::OpenOptions;
use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use polarized_core::SystemId;
use polarized_eve_logs::fake::{FakeLog, utf16};
use polarized_eve_logs::{Arrival, LineKind, LogNews, LogReader, Place};

use crate::common::{A, ARR, B, C};

/// 2026-08-27 19:25:20 UTC, and `secs` later.
fn at(secs: u64) -> SystemTime {
    UNIX_EPOCH + Duration::from_secs(1_787_858_720 + secs)
}

/// The news that Arr arrived in `system`.
fn arrived(secs: u64, system: SystemId, kind: LineKind) -> (u64, LogNews) {
    let place = Place::System(system);
    let at = at(secs);
    (ARR, LogNews::Arrived(Arrival { place, at, kind }))
}

/// Tells [`stand_in_for_the_client`] which file to write to.
const LOG: &str = "POLARIZED_TEST_LIVE_LOG";

/// Not a test, but the program that [`Client::open`] runs: it opens a file
/// once, adds each line it is given to it, and says when it has.
#[test]
fn stand_in_for_the_client() {
    let Some(path) = env::var_os(LOG) else {
        return;
    };
    let mut options = OpenOptions::new();
    options.append(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        // Others may read it, and not write to it.
        const FILE_SHARE_READ: u32 = 1;
        options.share_mode(FILE_SHARE_READ);
    }
    let mut log = options.open(path).unwrap();
    // Not to standard output, where the test harness writes too.
    let mut said = std::io::stderr();
    writeln!(said, "opened").unwrap();
    for line in std::io::stdin().lines() {
        let line = format!("\u{feff}{}\r\n", line.unwrap());
        log.write_all(&utf16(&line)).unwrap();
        writeln!(said, "written").unwrap();
    }
}

/// Another process that keeps a log open, as the EVE client does.
struct Client {
    process: Child,
    lines: ChildStdin,
    said: BufReader<std::process::ChildStderr>,
}

impl Client {
    fn open(log: &Path) -> Self {
        let mut process = Command::new(env::current_exe().unwrap())
            .args([
                "--exact",
                "--nocapture",
                "live_log::stand_in_for_the_client",
            ])
            .env(LOG, log)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let lines = process.stdin.take().unwrap();
        let said = BufReader::new(process.stderr.take().unwrap());
        let mut client = Self {
            process,
            lines,
            said,
        };
        client.wait_until_it_says("opened");
        client
    }

    /// Returns once `line` is written.
    fn write(&mut self, line: &str) {
        writeln!(self.lines, "{line}").unwrap();
        self.wait_until_it_says("written");
    }

    fn wait_until_it_says(&mut self, expected: &str) {
        let mut line = String::new();
        self.said.read_line(&mut line).unwrap();
        assert_eq!(line.trim_end(), expected);
    }

    fn close(mut self) {
        drop(self.lines);
        assert!(self.process.wait().unwrap().success());
    }
}

/// S19 (R2): Windows' listing of the folder doesn't show that an open file
/// grows, and macOS reports no change of one.
#[test]
fn each_line_another_process_adds_to_an_open_log_is_found_at_the_next_read() {
    let logs = tempfile::tempdir().unwrap();
    let log = FakeLog::start(logs.path(), ARR, "Arr Glarks", at(0));
    log.arrive(at(1), "J123555");
    let mut reader = LogReader::new(vec![logs.path().into()]);
    let mut client = Client::open(log.path());
    let old = arrived(1, A, LineKind::Old);
    assert_eq!(reader.read(&[ARR], at(2)), vec![old]);

    // No time passes, so the folder isn't listed again.
    client.write("[ 2026.08.27 19:25:40 ] EVE System > Channel changed to Local : J105443");
    let next = arrived(20, B, LineKind::Next);
    assert_eq!(reader.read(&[ARR], at(2)), vec![next]);
    client.write("[ 2026.08.27 19:25:41 ] Zed Zapper > o7");
    assert_eq!(reader.read(&[ARR], at(2)), vec![]);
    client.write("[ 2026.08.27 19:26:00 ] EVE System > Channel changed to Local : J214534");
    let next = arrived(40, C, LineKind::Next);
    assert_eq!(reader.read(&[ARR], at(2)), vec![next]);
    client.close();
}

/// S17 as Windows does it: a program can keep all others out of a file.
#[cfg(windows)]
#[test]
fn a_log_windows_has_locked_is_trouble_until_it_gives_the_missed_lines() {
    use std::os::windows::fs::OpenOptionsExt;

    let logs = tempfile::tempdir().unwrap();
    let log = FakeLog::start(logs.path(), ARR, "Arr Glarks", at(0));
    log.arrive(at(1), "J123555");
    let mut reader = LogReader::new(vec![logs.path().into()]);
    reader.read(&[ARR], at(2));

    log.arrive(at(10), "J105443");
    let lock = OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(log.path())
        .unwrap();
    let trouble = (ARR, LogNews::Trouble);
    assert_eq!(reader.read(&[ARR], at(10)), vec![trouble]);
    drop(lock);
    let missed = arrived(10, B, LineKind::Next);
    assert_eq!(
        reader.read(&[ARR], at(11)),
        vec![(ARR, LogNews::TroubleOver), missed]
    );
}

/// S20 with the mark Windows has for it. If the file were opened, its
/// arrival would be told.
#[cfg(windows)]
#[test]
fn a_file_windows_marks_as_online_only_is_not_opened() {
    use std::os::windows::fs::OpenOptionsExt;

    const FILE_ATTRIBUTE_OFFLINE: u32 = 0x1000;
    let logs = tempfile::tempdir().unwrap();
    let local = FakeLog::start(logs.path(), ARR, "Arr Glarks", at(0));
    local.arrive(at(1), "J123555");
    let newer = FakeLog::start(logs.path(), ARR, "Arr Glarks", at(10));
    newer.arrive(at(11), "J105443");
    let bytes = std::fs::read(newer.path()).unwrap();
    std::fs::remove_file(newer.path()).unwrap();
    // Marked from the start, as only a new file can be with the standard
    // library.
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .attributes(FILE_ATTRIBUTE_OFFLINE)
        .open(newer.path())
        .and_then(|mut file| file.write_all(&bytes))
        .unwrap();

    let mut reader = LogReader::new(vec![logs.path().into()]);
    let old = arrived(1, A, LineKind::Old);
    assert_eq!(reader.read(&[ARR], at(90)), vec![old]);
}
