//! Where the logs are looked for. S, F and N numbers are those of #541. The
//! operating system and its base folders are values, so every layout is
//! tested on every system.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use polarized_core::SystemId;
use polarized_eve_logs::fake::{FakeFiles, FakeLog};
use polarized_eve_logs::{
    Arrival, LineKind, LogFolders, LogNews, LogPlaces, LogReader, LogStatus, NotEveLogs, Os, Place,
    eve_logs_picked,
};

use crate::common::{A, ARR, B, C};

const BEE: u64 = 2112625429;

/// A computer's home folder, empty at first.
struct Home(tempfile::TempDir);

impl Home {
    fn new() -> Self {
        Self(tempfile::tempdir().unwrap())
    }

    fn path(&self, path: &str) -> PathBuf {
        self.0.path().join(path)
    }

    /// EVE has written chat logs under the folder `documents`. Returns its
    /// logs folder there.
    fn eve_logs_in(&self, documents: &str) -> PathBuf {
        let logs = self.path(documents).join("EVE/logs");
        fs::create_dir_all(logs.join("Chatlogs")).unwrap();
        logs
    }

    /// On `os`, whose Documents folder is `documents`.
    fn places(&self, os: Os, documents: Option<&str>) -> LogPlaces {
        LogPlaces {
            os,
            home: Some(self.0.path().into()),
            documents: documents.map(|path| self.path(path)),
        }
    }

    /// The default folders on Linux without a Documents folder.
    fn on_linux(&self) -> Vec<PathBuf> {
        found(&self.places(Os::Linux, None))
    }
}

fn found(places: &LogPlaces) -> Vec<PathBuf> {
    places.folders(&FakeFiles::default())
}

/// Where Proton keeps the Documents of EVE (Steam's app 8500) in a library.
const IN_LIBRARY: &str = "steamapps/compatdata/8500/pfx/drive_c/users/steamuser/Documents";

/// Writes the list of Steam's libraries as Steam does, in its folder
/// `steam`.
fn list_libraries(steam: &Path, libraries: &[&Path]) {
    let mut list = "\"libraryfolders\"\n{\n".to_owned();
    for (index, library) in libraries.iter().enumerate() {
        let path = library.to_str().unwrap().replace('\\', "\\\\");
        list += &format!(
            "\t\"{index}\"\n\t{{\n\t\t\"path\"\t\t\"{path}\"\n\t\t\"label\"\t\t\"\"\n\
             \t\t\"apps\"\n\t\t{{\n\t\t\t\"8500\"\t\t\"21474836480\"\n\t\t}}\n\t}}\n"
        );
    }
    list += "}\n";
    fs::create_dir_all(steam.join("steamapps")).unwrap();
    fs::write(steam.join("steamapps/libraryfolders.vdf"), list).unwrap();
}

/// S22 (F5): wherever Windows says that Documents is, here in OneDrive and
/// with a translated name.
#[test]
fn on_windows_the_logs_are_in_the_documents_folder() {
    let home = Home::new();
    let documents = "OneDrive - Some Corp/文档";
    let logs = home.eve_logs_in(documents);
    home.eve_logs_in("Documents");

    assert_eq!(found(&home.places(Os::Windows, Some(documents))), [logs]);
}

/// S22 (F5).
#[test]
fn on_linux_the_logs_are_in_each_prefix_that_eve_can_run_in() {
    let steam = ".local/share/Steam";
    let flatpak = ".var/app/com.valvesoftware.Steam/.local/share/Steam";
    let snap = "snap/steam/common/.local/share/Steam";
    for documents in [
        format!("{steam}/{IN_LIBRARY}"),
        format!("{flatpak}/{IN_LIBRARY}"),
        format!("{snap}/{IN_LIBRARY}"),
        "Games/eve-online/drive_c/users/arr/Documents".into(),
        ".wine/drive_c/users/arr/Documents".into(),
    ] {
        let home = Home::new();
        let logs = home.eve_logs_in(&documents);
        assert_eq!(home.on_linux(), [logs]);
    }
}

/// S22 (F5): also one that the Flatpak's Steam lists.
#[test]
fn every_steam_library_is_looked_in() {
    for steam in [
        ".local/share/Steam",
        ".var/app/com.valvesoftware.Steam/.local/share/Steam",
    ] {
        let home = Home::new();
        let steam = home.path(steam);
        let library = home.path("mnt/more games");
        list_libraries(&steam, &[&steam, &library]);
        let logs = home.eve_logs_in(&format!("mnt/more games/{IN_LIBRARY}"));
        assert_eq!(home.on_linux(), [logs]);
    }
}

/// F5: Wine can write to the user's own Documents.
#[test]
fn on_linux_the_users_own_documents_count_too() {
    let home = Home::new();
    let logs = home.eve_logs_in("Dokumente");
    assert_eq!(found(&home.places(Os::Linux, Some("Dokumente"))), [logs]);
}

/// F5: every place that exists.
#[test]
fn several_installs_are_all_found() {
    let home = Home::new();
    let steam = home.eve_logs_in(&format!(".local/share/Steam/{IN_LIBRARY}"));
    let wine = home.eve_logs_in(".wine/drive_c/users/arr/Documents");
    // EVE never wrote a chat log here.
    fs::create_dir_all(home.path("Games/eve-online/drive_c/users/arr/Documents/EVE/logs")).unwrap();
    assert_eq!(home.on_linux(), [steam, wine]);
}

/// Steam's folder has a second name, and Wine links to the user's own
/// Documents.
#[cfg(unix)]
#[test]
fn a_folder_with_two_names_is_found_once() {
    use std::os::unix::fs::symlink;

    let home = Home::new();
    let steam = home.eve_logs_in(&format!(".local/share/Steam/{IN_LIBRARY}"));
    fs::create_dir(home.path(".steam")).unwrap();
    symlink(home.path(".local/share/Steam"), home.path(".steam/steam")).unwrap();
    home.eve_logs_in("Documents");
    fs::create_dir_all(home.path(".wine/drive_c/users/arr")).unwrap();
    let in_wine = home.path(".wine/drive_c/users/arr/Documents");
    symlink(home.path("Documents"), &in_wine).unwrap();

    let places = home.places(Os::Linux, Some("Documents"));
    assert_eq!(found(&places), [steam, in_wine.join("EVE/logs")]);
}

/// S22 (F3): macOS would ask for permission if Polarized looked by itself.
#[test]
fn on_a_mac_there_is_no_default_folder_and_nothing_is_looked_at() {
    let home = Home::new();
    home.eve_logs_in("Documents");
    let files = FakeFiles::default();

    let places = home.places(Os::MacOs, Some("Documents"));

    assert_eq!(places.folders(&files), Vec::<PathBuf>::new());
    assert_eq!(files.asked(), 0);
}

/// Without knowing where anything is.
#[test]
fn without_base_folders_nothing_is_found() {
    for os in [Os::Windows, Os::MacOs, Os::Linux] {
        let nowhere = LogPlaces {
            os,
            home: None,
            documents: None,
        };
        assert_eq!(found(&nowhere), Vec::<PathBuf>::new());
    }
}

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

/// A reader that can be told where to look, and the files it reads.
struct Setup {
    home: Home,
    files: Arc<FakeFiles>,
    reader: LogReader,
}

impl Setup {
    /// Told nothing yet.
    fn new() -> Self {
        let files = Arc::new(FakeFiles::default());
        Self {
            home: Home::new(),
            reader: LogReader::with_files(Vec::new(), files.clone()),
            files,
        }
    }

    /// Told to look in the default folders of a Linux computer.
    fn on_linux() -> Self {
        let mut setup = Self::new();
        setup.look_in_the_default_folders();
        setup
    }

    fn look_in_the_default_folders(&mut self) {
        let places = self.home.places(Os::Linux, Some("Documents"));
        self.reader.look_in(LogFolders::Default(places));
    }

    /// What is told about Arr at `secs`.
    fn read(&mut self, secs: u64) -> Vec<LogNews> {
        let told = self.reader.read(&[ARR], at(secs));
        told.into_iter().map(|(_, news)| news).collect()
    }

    fn arr_logs_in(&self, logs: &Path, secs: u64) -> FakeLog {
        FakeLog::start(logs, ARR, "Arr Glarks", at(secs))
    }
}

fn reading(folder: &Path) -> Option<LogStatus> {
    Some(LogStatus::Reading(folder.into()))
}

/// S105 (F8, N1): looking for a folder isn't free, so not at every read.
#[test]
fn a_folder_that_appears_is_found_a_minute_after_the_last_look() {
    let mut setup = Setup::on_linux();
    assert_eq!(setup.reader.status(), Some(LogStatus::Looking));
    setup.read(0);
    assert_eq!(setup.reader.status(), Some(LogStatus::NotFound));

    let logs = setup.home.eve_logs_in("Documents");
    let log = setup.arr_logs_in(&logs, 5);
    log.arrive(at(6), "J123555");
    log.arrive(at(30), "J105443");
    assert_eq!(setup.read(59), vec![]);
    assert_eq!(setup.reader.status(), Some(LogStatus::NotFound));
    // J2: what was written before is no news.
    assert_eq!(setup.read(60), vec![arrived(30, B, LineKind::Old)]);
    assert_eq!(setup.reader.status(), reading(&logs));

    log.arrive(at(61), "J214534");
    assert_eq!(setup.read(61), vec![arrived(61, C, LineKind::Next)]);
}

/// F8: also when the only folder there was is gone, such as on a disk that
/// was unplugged.
#[test]
fn when_the_only_folder_is_gone_another_is_looked_for() {
    let mut setup = Setup::on_linux();
    let first = setup.home.eve_logs_in("Documents");
    setup.arr_logs_in(&first, 0).arrive(at(1), "J123555");
    setup.read(2);
    assert_eq!(setup.reader.status(), reading(&first));

    fs::remove_dir_all(&first).unwrap();
    assert_eq!(setup.read(5), vec![LogNews::Trouble]);
    assert_eq!(setup.reader.status(), Some(LogStatus::NotFound));
    let second = setup.home.eve_logs_in(".wine/drive_c/users/arr/Documents");
    // Arr has no log there, so nobody would otherwise know that its old one
    // is of no use any more.
    assert_eq!(setup.read(62), vec![LogNews::Gone]);
    assert_eq!(setup.reader.status(), reading(&second));
}

/// N1: with several folders the one in use is told, that of the newest Local
/// file of any character.
#[test]
fn the_folder_of_the_newest_local_file_is_told() {
    let mut setup = Setup::new();
    let steam = setup
        .home
        .eve_logs_in(&format!(".local/share/Steam/{IN_LIBRARY}"));
    let wine = setup.home.eve_logs_in(".wine/drive_c/users/arr/Documents");
    setup.look_in_the_default_folders();
    let both = [ARR, BEE];
    setup.reader.read(&both, at(0));
    assert_eq!(setup.reader.status(), reading(&steam), "no log in either");

    setup.arr_logs_in(&wine, 10).arrive(at(11), "J123555");
    setup.reader.read(&both, at(12));
    assert_eq!(setup.reader.status(), reading(&wine));
    FakeLog::start(&steam, BEE, "Bee Pilot", at(20)).arrive(at(21), "J105443");
    // Another channel's file says nothing about where the client logs.
    FakeLog::start_channel(&wine, ARR, "Arr Glarks", at(30), "Fleet", "fleet_123");
    setup.reader.read(&both, at(32));
    assert_eq!(setup.reader.status(), reading(&steam));
}

/// N1 and R10.
#[test]
fn a_folder_that_cannot_be_read_is_told() {
    let mut setup = Setup::on_linux();
    let logs = setup.home.eve_logs_in("Documents");
    setup.read(0);
    setup.files.lock(&logs.join("Chatlogs"));
    setup.read(3);
    assert_eq!(
        setup.reader.status(),
        Some(LogStatus::CantRead(logs.clone()))
    );
    setup.files.unlock(&logs.join("Chatlogs"));
    setup.read(6);
    assert_eq!(setup.reader.status(), reading(&logs));
}

/// N3 and N4: a chosen folder that is gone can't be read. That is the reason
/// for characters without a log in it too, rather than that the client
/// doesn't log chat. Without a default folder there is nothing to say (N2).
#[test]
fn a_given_folder_that_is_gone_is_trouble_and_a_default_one_is_not() {
    let mut setup = Setup::new();
    let logs = setup.home.eve_logs_in("elsewhere");
    setup.reader.look_in(LogFolders::Given(vec![logs.clone()]));
    assert_eq!(setup.read(0), vec![], "no log in it");

    fs::remove_dir_all(&logs).unwrap();
    assert_eq!(setup.read(3), vec![LogNews::Trouble]);
    assert_eq!(
        setup.reader.status(),
        Some(LogStatus::CantRead(logs.clone()))
    );
    setup.arr_logs_in(&logs, 4).arrive(at(5), "J123555");
    let first = arrived(5, A, LineKind::StartsFile);
    assert_eq!(setup.read(6), vec![LogNews::TroubleOver, first]);

    let mut setup = Setup::on_linux();
    let logs = setup.home.eve_logs_in("Documents");
    setup.read(0);
    fs::remove_dir_all(&logs).unwrap();
    assert_eq!(setup.read(3), vec![]);
    assert_eq!(setup.reader.status(), Some(LogStatus::NotFound));
}

/// F4 and V3.
#[test]
fn switched_off_nothing_is_opened_or_looked_at() {
    let mut setup = Setup::on_linux();
    let logs = setup.home.eve_logs_in("Documents");
    let log = setup.arr_logs_in(&logs, 0);
    log.arrive(at(1), "J123555");
    setup.read(2);

    setup.reader.look_in(LogFolders::Off);
    let asked = setup.files.asked();
    log.arrive(at(3), "J105443");
    // Told once.
    assert_eq!(setup.read(3), vec![LogNews::Gone]);
    for secs in 4..100 {
        assert_eq!(setup.read(secs), vec![]);
    }
    assert_eq!(setup.files.asked(), asked);
    assert_eq!(setup.reader.status(), None);

    // J2: on again, what was written meanwhile is no news.
    setup.look_in_the_default_folders();
    assert_eq!(setup.reader.status(), Some(LogStatus::Looking));
    assert_eq!(setup.read(100), vec![arrived(3, B, LineKind::Old)]);
    assert_eq!(setup.reader.status(), reading(&logs));
}

/// J2: as from the default folders to another folder, and back.
#[test]
fn in_other_folders_every_log_is_an_old_one() {
    let mut setup = Setup::on_linux();
    let first = setup.home.eve_logs_in("Documents");
    let second = setup.home.eve_logs_in("elsewhere");
    setup.arr_logs_in(&first, 100).arrive(at(101), "J123555");
    setup.arr_logs_in(&second, 0).arrive(at(1), "J214534");
    setup.read(110);

    setup
        .reader
        .look_in(LogFolders::Given(vec![second.clone()]));
    // Older than the one followed until now, and the newest there.
    let old = arrived(1, C, LineKind::Old);
    assert_eq!(setup.read(111), vec![LogNews::Gone, old]);
    assert_eq!(setup.reader.status(), reading(&second));

    // Told the same again, as at every read, nothing begins anew.
    setup.reader.look_in(LogFolders::Given(vec![second]));
    assert_eq!(setup.read(112), vec![]);

    setup.look_in_the_default_folders();
    let old = arrived(101, A, LineKind::Old);
    assert_eq!(setup.read(113), vec![LogNews::Gone, old]);
}

/// S103 (F7): the logs folder, the one it is in or the one in it.
#[test]
fn the_user_may_pick_any_of_three_folders() {
    let home = Home::new();
    let logs = home.eve_logs_in("Documents");
    for picked in ["EVE", "EVE/logs", "EVE/logs/Chatlogs"] {
        let picked = home.path("Documents").join(picked);
        let found = eve_logs_picked(&picked, Arc::new(FakeFiles::default()));
        assert_eq!(found, Ok(logs.clone()), "{picked:?}");
    }
}

/// S103 (F7).
#[test]
fn a_folder_without_chat_logs_is_none_of_eves() {
    let home = Home::new();
    home.eve_logs_in("Documents");
    fs::create_dir(home.path("Documents/EVE/logs/Gamelogs")).unwrap();
    fs::create_dir(home.path("Pictures")).unwrap();
    fs::write(home.path("Pictures/Chatlogs"), "a file").unwrap();
    for picked in [
        "Documents",
        "Documents/EVE/logs/Gamelogs",
        "Pictures",
        "gone",
    ] {
        let found = eve_logs_picked(&home.path(picked), Arc::new(FakeFiles::default()));
        assert_eq!(found, Err(NotEveLogs::NoChatLogs), "{picked}");
    }
}

/// F7: a folder that can't be read is no use either, but for another reason.
/// Nor can the user wait for one that never answers.
#[test]
fn picking_a_folder_that_cannot_be_read_says_so() {
    let home = Home::new();
    let logs = home.eve_logs_in("Documents");
    let files = Arc::new(FakeFiles::default());
    files.lock(&logs.join("Chatlogs"));
    let found = eve_logs_picked(&logs, files.clone());
    assert_eq!(found, Err(NotEveLogs::CantRead));

    files.unlock(&logs.join("Chatlogs"));
    files.hang(&logs.join("Chatlogs"));
    assert_eq!(
        eve_logs_picked(&logs, files.clone()),
        Err(NotEveLogs::CantRead)
    );
    files.answer_again(&logs.join("Chatlogs"));
}

/// F3: on a Mac, looking at anything but the folder that was picked and what
/// is in it would bring up a question for permission.
#[test]
fn only_what_is_in_the_picked_folder_is_looked_at() {
    let home = Home::new();
    home.eve_logs_in("Documents");
    let files = Arc::new(FakeFiles::default());
    let picked = home.path("Documents/EVE/other");
    fs::create_dir(&picked).unwrap();
    let found = eve_logs_picked(&picked, files.clone());
    assert_eq!(found, Err(NotEveLogs::NoChatLogs));
    assert_eq!(files.asked(), 2, "Chatlogs and logs/Chatlogs in it");
}
