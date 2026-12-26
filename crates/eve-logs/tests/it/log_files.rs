//! The log reader finds the right file and keeps reading it, whatever the
//! client and the operating system do with it. S and rule numbers are those
//! of #541.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use polarized_core::SystemId;
use polarized_eve_logs::fake::{FakeFiles, FakeLog};
use polarized_eve_logs::{Arrival, LineKind, LogNews, LogReader, Place};

use crate::common::{A, ARR, B, C};

const BEE: u64 = 2112625429;

/// Only bounds a failure.
const PATIENCE: Duration = Duration::from_secs(20);

/// The channel ID of a chat channel a player made.
const PLAYER_CHANNEL: &str = "player_-71234567";

/// 2026-08-27 19:25:20 UTC, and `secs` later.
fn at(secs: u64) -> SystemTime {
    UNIX_EPOCH + Duration::from_secs(1_787_858_720 + secs)
}

fn arrived(secs: u64, system: SystemId, kind: LineKind) -> LogNews {
    LogNews::Arrived(Arrival {
        place: Place::System(system),
        at: at(secs),
        kind,
    })
}

/// An EVE logs folder that a reader follows Arr's log in.
struct Setup {
    logs: tempfile::TempDir,
    files: Arc<FakeFiles>,
    reader: LogReader,
}

impl Setup {
    /// With an empty folder.
    fn new() -> Self {
        let logs = tempfile::tempdir().unwrap();
        fs::create_dir(logs.path().join("Chatlogs")).unwrap();
        let files = Arc::new(FakeFiles::default());
        let reader = LogReader::with_files(vec![logs.path().into()], files.clone());
        Self {
            logs,
            files,
            reader,
        }
    }

    /// A Local file of Arr's, started at `secs`.
    fn arr_logs_in(&self, secs: u64) -> FakeLog {
        FakeLog::start(self.logs.path(), ARR, "Arr Glarks", at(secs))
    }

    /// A file of Arr's from another channel.
    fn arr_opens(&self, secs: u64, channel: &str, channel_id: &str) -> FakeLog {
        let logs = self.logs.path();
        FakeLog::start_channel(logs, ARR, "Arr Glarks", at(secs), channel, channel_id)
    }

    fn chatlogs(&self) -> PathBuf {
        self.logs.path().join("Chatlogs")
    }

    /// What is told about Arr at `secs`.
    fn read(&mut self, secs: u64) -> Vec<LogNews> {
        let told = self.reader.read(&[ARR], at(secs));
        told.into_iter()
            .map(|(id, news)| {
                assert_eq!(id, ARR);
                news
            })
            .collect()
    }
}

/// What `read` tells once there is something to tell.
fn eventually(mut read: impl FnMut() -> Vec<(u64, LogNews)>) -> Vec<(u64, LogNews)> {
    let started = Instant::now();
    loop {
        let told = read();
        if !told.is_empty() {
            return told;
        }
        assert!(started.elapsed() < PATIENCE, "nothing was told");
        thread::sleep(Duration::from_millis(5));
    }
}

/// S11 (R5): wherever the client is caught in its writing, in the header, a
/// line or a character. S10's byte order marks are in it.
#[test]
fn a_file_cut_after_any_byte_gives_each_arrival_once() {
    let whole = Setup::new();
    let log = whole.arr_logs_in(0);
    log.arrive(at(1), "J123555");
    log.line(at(20), "Zed Zapper", "o7 本地");
    log.arrive(at(60), "J105443");
    let bytes = fs::read(log.path()).unwrap();
    let name = log.path().file_name().unwrap();

    for cut in 0..=bytes.len() {
        let mut setup = Setup::new();
        assert_eq!(setup.read(0), vec![]);
        let path = setup.chatlogs().join(name);
        fs::write(&path, &bytes[..cut]).unwrap();
        let mut told = setup.read(3);
        fs::write(&path, &bytes).unwrap();
        told.extend(setup.read(6));
        // It is right to say so until the first arrival is complete.
        told.retain(|news| *news != LogNews::NothingRecognised);
        assert_eq!(
            told,
            vec![
                arrived(1, A, LineKind::StartsFile),
                arrived(60, B, LineKind::Next),
            ],
            "cut after {cut} bytes"
        );
    }
}

/// S12 (R4): the channel's name is translated, its ID isn't.
#[test]
fn local_is_found_by_its_header_whatever_the_file_is_called() {
    for channel in ["Lokal", "Any_other word"] {
        let mut setup = Setup::new();
        let log = setup.arr_opens(0, channel, "local");
        log.arrive(at(1), "J123555");
        assert_eq!(setup.read(5), vec![arrived(1, A, LineKind::Old)]);
    }

    let mut setup = Setup::new();
    let log = setup.arr_opens(0, "Local", PLAYER_CHANNEL);
    log.arrive(at(1), "J123555");
    assert_eq!(setup.read(5), vec![], "a player's channel called Local");
}

/// S13 (R3).
#[test]
fn files_of_characters_not_logged_in_to_polarized_are_never_opened() {
    let mut setup = Setup::new();
    let bee = FakeLog::start(setup.logs.path(), BEE, "Bee Pilot", at(2));
    bee.arrive(at(3), "J105443");
    setup.arr_logs_in(0).arrive(at(1), "J123555");

    assert_eq!(setup.read(5), vec![arrived(1, A, LineKind::Old)]);
    setup.read(8);
    assert!(setup.files.reads(bee.path()).is_empty());
}

/// S14 (R3).
#[test]
fn the_newest_local_file_of_all_folders_is_followed() {
    let first = Setup::new();
    let second = Setup::new();
    first.arr_logs_in(0).arrive(at(1), "J123555");
    second.arr_logs_in(60).arrive(at(61), "J105443");
    let folders = [&first, &second].map(|setup| setup.logs.path().into());

    let mut reader = LogReader::new(folders.to_vec());
    let of_arr = |news| vec![(ARR, news)];
    let old = arrived(61, B, LineKind::Old);
    assert_eq!(reader.read(&[ARR], at(90)), of_arr(old));

    // S16: the next login writes to the first folder again.
    first.arr_logs_in(100).arrive(at(101), "J214534");
    let new = arrived(101, C, LineKind::StartsFile);
    assert_eq!(reader.read(&[ARR], at(103)), of_arr(new));
}

/// S15 (R4): other channels hold what players write to each other.
#[test]
fn only_the_start_of_another_channels_file_is_read_and_only_once() {
    let mut setup = Setup::new();
    setup.arr_logs_in(0).arrive(at(1), "J123555");
    let fleet = setup.arr_opens(2, "Fleet", "fleet_12345678901234");
    for _ in 0..1000 {
        fleet.line(at(3), "Zed Zapper", "x up for the next one");
    }

    assert_eq!(setup.read(5), vec![arrived(1, A, LineKind::Old)]);
    setup.read(8);
    fleet.line(at(9), "Zed Zapper", "x");
    setup.read(11);
    assert_eq!(setup.files.reads(fleet.path()), vec![512]);
}

/// So those 512 bytes hold nothing that players wrote, as the README says.
#[test]
fn a_files_first_message_comes_after_the_part_that_is_read_of_every_channel() {
    let setup = Setup::new();
    // Nothing in a header is shorter than one character.
    let log = FakeLog::start_channel(setup.logs.path(), ARR, "A", at(0), "A", "a");
    assert!(fs::read(log.path()).unwrap().len() >= 512);
}

/// S17 (R10, C6).
#[test]
fn a_locked_file_is_trouble_until_it_gives_the_missed_lines() {
    let mut setup = Setup::new();
    let log = setup.arr_logs_in(0);
    log.arrive(at(1), "J123555");
    setup.read(2);

    log.arrive(at(10), "J105443");
    setup.files.lock(log.path());
    assert_eq!(setup.read(10), vec![LogNews::Trouble]);
    assert_eq!(setup.read(11), vec![], "told once");
    log.arrive(at(12), "J214534");
    setup.files.unlock(log.path());
    assert_eq!(
        setup.read(12),
        vec![
            LogNews::TroubleOver,
            arrived(10, B, LineKind::Next),
            arrived(12, C, LineKind::Next),
        ]
    );
}

/// J2: a file that was there at the first look holds arrivals from before,
/// even if it could only be opened later.
#[test]
fn a_file_locked_at_the_first_look_is_still_an_old_one() {
    let mut setup = Setup::new();
    setup.arr_logs_in(0).arrive(at(1), "J214534");
    let log = setup.arr_logs_in(10);
    log.arrive(at(11), "J123555");
    log.arrive(at(60), "J105443");
    setup.files.lock(log.path());
    assert!(setup.read(90).contains(&LogNews::Trouble));

    setup.files.unlock(log.path());
    assert_eq!(
        setup.read(91),
        vec![LogNews::TroubleOver, arrived(60, B, LineKind::Old)]
    );
}

/// J2: whatever the client adds to a file it hadn't finished the header of
/// is new.
#[test]
fn a_file_without_a_header_at_the_first_look_is_a_new_one() {
    let mut setup = Setup::new();
    let log = setup.arr_logs_in(0);
    let header = fs::read(log.path()).unwrap();
    fs::write(log.path(), &header[..100]).unwrap();
    assert_eq!(setup.read(0), vec![]);

    fs::write(log.path(), &header).unwrap();
    log.arrive(at(1), "J123555");
    assert_eq!(setup.read(1), vec![arrived(1, A, LineKind::StartsFile)]);
}

/// R10: without a log yet, a folder that can't be listed may be hiding it.
#[test]
fn a_folder_that_cannot_be_listed_is_trouble_only_for_those_without_a_log() {
    let mut setup = Setup::new();
    let log = setup.arr_logs_in(0);
    log.arrive(at(1), "J123555");
    let chatlogs = setup.chatlogs();
    setup.files.lock(&chatlogs);
    assert_eq!(setup.read(5), vec![LogNews::Trouble]);
    setup.files.unlock(&chatlogs);
    assert_eq!(
        setup.read(8),
        vec![LogNews::TroubleOver, arrived(1, A, LineKind::Old)]
    );

    setup.files.lock(&chatlogs);
    log.arrive(at(11), "J105443");
    assert_eq!(setup.read(11), vec![arrived(11, B, LineKind::Next)]);
}

/// S18 (R1, R10).
#[test]
fn a_read_that_never_returns_is_trouble_and_the_others_are_still_read() {
    let Setup {
        logs,
        files,
        mut reader,
    } = Setup::new();
    let arr = FakeLog::start(logs.path(), ARR, "Arr Glarks", at(0));
    arr.arrive(at(1), "J123555");
    let bee = FakeLog::start(logs.path(), BEE, "Bee Pilot", at(0));
    bee.arrive(at(1), "J123555");
    let both = [ARR, BEE];
    reader.read(&both, at(2));

    files.hang(arr.path());
    arr.arrive(at(10), "J105443");
    bee.arrive(at(10), "J105443");
    let next = |secs, system| arrived(secs, system, LineKind::Next);
    assert_eq!(
        reader.read(&both, at(10)),
        vec![(ARR, LogNews::Trouble), (BEE, next(10, B))]
    );
    bee.arrive(at(11), "J214534");
    assert_eq!(reader.read(&both, at(11)), vec![(BEE, next(11, C))]);

    files.answer_again(arr.path());
    let told = eventually(|| reader.read(&both, at(12)));
    assert_eq!(told, [LogNews::TroubleOver, next(10, B)].map(|t| (ARR, t)));
}

/// R1, as when macOS waits for the user to allow it.
#[test]
fn a_folder_that_never_answers_does_not_stop_the_logs_already_followed() {
    let mut setup = Setup::new();
    let log = setup.arr_logs_in(0);
    log.arrive(at(1), "J123555");
    setup.read(2);

    setup.files.hang(&setup.chatlogs());
    log.arrive(at(5), "J105443");
    assert_eq!(setup.read(5), vec![arrived(5, B, LineKind::Next)]);
    // Without a log, nobody can tell whether Bee has one.
    let both = [ARR, BEE];
    let trouble = vec![(BEE, LogNews::Trouble)];
    assert_eq!(setup.reader.read(&both, at(8)), trouble);

    setup.files.answer_again(&setup.chatlogs());
    let over = vec![(BEE, LogNews::TroubleOver)];
    assert_eq!(eventually(|| setup.reader.read(&both, at(11))), over);
}

/// S20 (R3): opening it would download it. The client's own file never is
/// one.
#[test]
fn a_file_kept_online_only_is_never_opened() {
    let mut setup = Setup::new();
    setup.arr_logs_in(0).arrive(at(1), "J123555");
    let online = setup.arr_logs_in(10);
    online.arrive(at(11), "J105443");
    setup.files.keep_online_only(online.path());

    assert_eq!(setup.read(90), vec![arrived(1, A, LineKind::Old)]);
    setup.read(93);
    assert!(setup.files.reads(online.path()).is_empty());
}

/// OneDrive can take a file's content away at any time.
#[test]
fn a_log_that_becomes_online_only_is_not_opened_again() {
    let mut setup = Setup::new();
    let log = setup.arr_logs_in(0);
    log.arrive(at(1), "J123555");
    setup.read(2);
    let reads = setup.files.reads(log.path());

    log.line(at(3), "Zed Zapper", "o7");
    setup.files.keep_online_only(log.path());
    assert_eq!(setup.read(3), vec![]);
    assert_eq!(setup.files.reads(log.path()), reads);
}

/// S21 (V1): in what is told, and in what a careless `{:?}` would log.
#[test]
fn trouble_says_nothing_of_what_players_wrote() {
    const SECRET: &str = "Zed Zapper";
    let troubled: [fn(&Setup, &Path); 2] = [
        |setup, log| setup.files.lock(log),
        |_, log| fs::remove_file(log).unwrap(),
    ];
    for trouble in troubled {
        let mut setup = Setup::new();
        let log = setup.arr_logs_in(0);
        log.arrive(at(1), "J123555");
        log.line(at(2), SECRET, SECRET);
        setup.read(3);
        log.line(at(4), SECRET, SECRET);
        trouble(&setup, log.path());

        let told = setup.read(4);
        assert_eq!(told, vec![LogNews::Trouble]);
        assert!(!format!("{told:?} {:?}", setup.reader).contains(SECRET));
    }
}
