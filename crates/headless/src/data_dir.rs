//! Where the always-on member keeps its installation.

use std::ffi::OsString;
use std::io;
use std::path::{Path, PathBuf};

/// The data directory's name under `$XDG_DATA_HOME`. Deliberately not the
/// desktop app's, so one machine can run both as separate members.
pub const DIR_NAME: &str = "polarized-headless";

/// The data directory: `flag` (`--data-dir`) if given, else
/// `$STATE_DIRECTORY` (systemd's `StateDirectory=`), else
/// `$XDG_DATA_HOME/polarized-headless`, else
/// `$HOME/.local/share/polarized-headless`. `None` with none of these.
/// Empty variables count as unset.
pub fn resolve(flag: Option<PathBuf>, env: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    if flag.is_some() {
        return flag;
    }
    let var = |key| env(key).filter(|v| !v.is_empty()).map(PathBuf::from);
    if let Some(state) = var("STATE_DIRECTORY") {
        // systemd joins several directories with ':'; the unit names one.
        return Some(state);
    }
    if let Some(data) = var("XDG_DATA_HOME") {
        return Some(data.join(DIR_NAME));
    }
    var("HOME").map(|home| home.join(".local/share").join(DIR_NAME))
}

/// [`resolve`] against this process's environment.
pub fn from_env(flag: Option<PathBuf>) -> Option<PathBuf> {
    resolve(flag, |key| std::env::var_os(key))
}

/// Makes the data directory `path`, readable by its user only (mode
/// 0700), if there is none; one already there is left as it is. Before
/// anything else creates it, so no umask makes it reachable by others.
pub fn create(path: &Path) -> io::Result<()> {
    use std::os::unix::fs::DirBuilderExt;
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env<'a>(vars: &'a [(&str, &str)]) -> impl Fn(&str) -> Option<OsString> + 'a {
        move |key| {
            vars.iter()
                .find(|(k, _)| *k == key)
                .map(|(_, v)| OsString::from(v))
        }
    }

    #[test]
    fn state_directory_comes_first() {
        let vars = [
            ("STATE_DIRECTORY", "/var/lib/polarized"),
            ("XDG_DATA_HOME", "/home/u/.data"),
            ("HOME", "/home/u"),
        ];
        assert_eq!(
            resolve(None, env(&vars)),
            Some(PathBuf::from("/var/lib/polarized"))
        );
    }

    #[test]
    fn then_xdg_data_home() {
        let vars = [("XDG_DATA_HOME", "/home/u/.data"), ("HOME", "/home/u")];
        assert_eq!(
            resolve(None, env(&vars)),
            Some(PathBuf::from("/home/u/.data/polarized-headless"))
        );
    }

    #[test]
    fn then_local_share_under_home() {
        let vars = [("HOME", "/home/u")];
        assert_eq!(
            resolve(None, env(&vars)),
            Some(PathBuf::from("/home/u/.local/share/polarized-headless"))
        );
    }

    #[test]
    fn empty_variables_are_ignored() {
        let vars = [
            ("STATE_DIRECTORY", ""),
            ("XDG_DATA_HOME", ""),
            ("HOME", "/home/u"),
        ];
        assert_eq!(
            resolve(None, env(&vars)),
            Some(PathBuf::from("/home/u/.local/share/polarized-headless"))
        );
    }

    #[test]
    fn the_flag_overrides_both() {
        let vars = [
            ("STATE_DIRECTORY", "/var/lib/polarized"),
            ("XDG_DATA_HOME", "/home/u/.data"),
        ];
        assert_eq!(
            resolve(Some(PathBuf::from("/srv/pz")), env(&vars)),
            Some(PathBuf::from("/srv/pz"))
        );
    }

    #[test]
    fn nothing_to_go_on() {
        assert_eq!(resolve(None, env(&[])), None);
    }
}
