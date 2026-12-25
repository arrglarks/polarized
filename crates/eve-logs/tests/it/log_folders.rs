//! Where the logs are looked for. S, F and N numbers are those of #541. The
//! operating system and its base folders are values, so every layout is
//! tested on every system.

use std::fs;
use std::path::{Path, PathBuf};

use polarized_eve_logs::fake::FakeFiles;
use polarized_eve_logs::{LogPlaces, Os};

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
