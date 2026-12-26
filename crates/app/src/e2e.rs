//! The end-to-end tests' seam (feature `e2e`, debug builds only): command
//! line options that point the app at a throwaway data directory, at a
//! fake EVE SSO and ESI (`polarized_esi::fake::FakeSso`, run by
//! `examples/fake_eve.rs`) instead of CCP, and at a local test network
//! instead of Tor.
//!
//! - `--e2e-data-dir <path>`: the data directory, instead of the OS one.
//! - `--e2e-fake-eve <url>`: the fake's URL. Logins go to its SSO, which
//!   logs in at once through a plain HTTP "browser", refresh tokens stay in
//!   memory, and characters are polled from its ESI.
//! - `--e2e-network <dir>`: share maps over [`transport::LocalTransport`]
//!   (TCP on 127.0.0.1, services found through files in `<dir>`) instead
//!   of Tor, with Tor shown as ready. App instances given the same `<dir>`
//!   reach each other. Without it the app uses Tor as usual.
//! - `--e2e-recheck-after <secs>`: gated maps re-check their characters
//!   and their peers' every `<secs>` seconds, asking the fake ESI each
//!   time, and retry a re-check that couldn't reach it as often, instead
//!   of hourly ([`RecheckTiming::Every`]).
//! - `--e2e-github <url>`: check for new versions there, at once on launch,
//!   instead of on GitHub. Without it the check goes to a closed local port.
//! - `--e2e-zkillboard <url>`: read kills there instead of from zKillboard.
//!   Without it the feed is at a closed local port.
//! - `--e2e-eve-logs <dir>`: the user's Documents folder, as on Linux: EVE's
//!   logs are in `EVE/logs` in it. Without it they are looked for nowhere.
//! - `--e2e-log-notice-after <secs>`: a chosen logs folder is told about once
//!   it has been unreadable for `<secs>` seconds, instead of 10.
//! - `--e2e-folder-picker <file>`: asked for a folder, the user picks the one
//!   whose path is in `<file>` at that moment, without a dialog, or cancels if
//!   there is none. Without it they always cancel.
//! - `--e2e-alerts`: play the sound of a kill warning and send its desktop
//!   notification, to check them by hand with the fakes. Without it there
//!   is only the notice, so that the tests disturb nobody.
//!
//! EVE-Scout's feed is never fetched from the live API: it points at a
//! closed local port, so the Network menu says it wasn't reached.
//!
//! The release build never has this module, so it only ever talks to CCP,
//! and to peers only over Tor.

mod transport;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use polarized_eve_logs::{LogPlaces, Os};
use polarized_net_arti::TorStatus;
use polarized_releases::ReleasesConfig;
use polarized_runtime::RecheckTiming;
use polarized_zkillboard::ZkillboardConfig;

use polarized_esi::fake::{HttpBrowser, MemoryKeychain, esi_config_at, sso_config_at};

use crate::{FolderPicker, Login, Network};

#[cfg(not(debug_assertions))]
compile_error!("the `e2e` feature is for end-to-end tests of debug builds only");

/// A local port nothing listens on.
fn nowhere() -> url::Url {
    url::Url::parse("http://127.0.0.1:9/").expect("a valid URL")
}

/// EVE-Scout's feed at [`nowhere`], so no end-to-end test calls the live
/// API.
pub fn eve_scout() -> polarized_eve_scout::EveScoutConfig {
    polarized_eve_scout::EveScoutConfig {
        base_url: nowhere(),
        timeout: Duration::from_secs(5),
    }
}

/// The URL given to `option`.
fn url_after(option: &str, value: Option<String>) -> url::Url {
    let value = value.unwrap_or_default();
    url::Url::parse(&value).unwrap_or_else(|e| panic!("{option} {value:?}: {e}"))
}

/// The number of seconds given to `option`.
fn seconds_after(option: &str, value: Option<String>) -> Duration {
    let value = value.unwrap_or_default();
    let secs = value.parse().ok().filter(|&secs: &u64| secs > 0);
    Duration::from_secs(
        secs.unwrap_or_else(|| panic!("{option} {value:?}: not a number of seconds")),
    )
}

/// Picks the folder whose path is in this file.
struct PresetPicker(Option<PathBuf>);

impl FolderPicker for PresetPicker {
    fn pick_folder(&self, _: &str, _: Option<&Path>) -> Result<Option<PathBuf>, String> {
        let file = self.0.as_ref();
        let answer = file.and_then(|file| std::fs::read_to_string(file).ok());
        Ok(answer.filter(|path| !path.is_empty()).map(PathBuf::from))
    }
}

/// What the command line asked to override.
#[derive(Debug, Default)]
pub struct Overrides {
    pub data_dir: Option<PathBuf>,
    pub fake_eve: Option<url::Url>,
    pub network: Option<PathBuf>,
    pub recheck_after: Option<Duration>,
    pub github: Option<url::Url>,
    pub zkillboard: Option<url::Url>,
    pub eve_logs: Option<PathBuf>,
    pub folder_picker: Option<PathBuf>,
    pub log_notice_after: Option<Duration>,
    pub alerts: bool,
}

impl Overrides {
    /// Reads the options from the process's arguments. Anything else is
    /// left alone.
    pub fn from_args() -> Self {
        let mut overrides = Self::default();
        let mut args = std::env::args().skip(1);
        while let Some(arg) = args.next() {
            match arg.as_str() {
                "--e2e-data-dir" => overrides.data_dir = args.next().map(PathBuf::from),
                "--e2e-network" => overrides.network = args.next().map(PathBuf::from),
                "--e2e-fake-eve" => overrides.fake_eve = Some(url_after(&arg, args.next())),
                "--e2e-github" => overrides.github = Some(url_after(&arg, args.next())),
                "--e2e-zkillboard" => {
                    overrides.zkillboard = Some(url_after(&arg, args.next()));
                }
                "--e2e-eve-logs" => overrides.eve_logs = args.next().map(PathBuf::from),
                "--e2e-folder-picker" => {
                    overrides.folder_picker = args.next().map(PathBuf::from);
                }
                "--e2e-alerts" => overrides.alerts = true,
                "--e2e-recheck-after" => {
                    overrides.recheck_after = Some(seconds_after(&arg, args.next()));
                }
                "--e2e-log-notice-after" => {
                    overrides.log_notice_after = Some(seconds_after(&arg, args.next()));
                }
                _ => {}
            }
        }
        overrides
    }

    /// Logins against the fake EVE, if one was given.
    pub fn login(&self) -> Option<Login> {
        let base = self.fake_eve.as_ref()?;
        Some(Login {
            config: sso_config_at(base),
            esi: esi_config_at(base),
            keychain: Arc::new(MemoryKeychain::default()),
            browser: Arc::new(HttpBrowser),
        })
    }

    /// How often gated maps re-check: as asked, else as in production.
    pub fn recheck(&self) -> RecheckTiming {
        self.recheck_after
            .map_or(RecheckTiming::Standard, RecheckTiming::Every)
    }

    /// Where to look for new versions: the fake GitHub, if one was given,
    /// and never the real one.
    pub fn releases(&self) -> ReleasesConfig {
        ReleasesConfig {
            base_url: self.github.clone().unwrap_or_else(nowhere),
            timeout: Duration::from_secs(5),
            first_check_after: Duration::ZERO,
            ..ReleasesConfig::github()
        }
    }

    /// Where zKillboard's feed is: the fake, if one was given, and never
    /// the real one.
    pub fn zkillboard(&self) -> ZkillboardConfig {
        ZkillboardConfig {
            base_url: self.zkillboard.clone().unwrap_or_else(nowhere),
            timeout: Duration::from_secs(5),
            no_file_spread: None,
        }
    }

    /// Where to look for EVE's logs: in the folder given, if one was, and
    /// never where the user's own are.
    pub fn log_places(&self) -> LogPlaces {
        LogPlaces {
            os: Os::Linux,
            home: None,
            documents: self.eve_logs.clone(),
        }
    }

    /// What picks a folder for the user: never a dialog.
    pub fn folder_picker(&self) -> Arc<dyn FolderPicker> {
        Arc::new(PresetPicker(self.folder_picker.clone()))
    }

    /// How long a chosen logs folder is unreadable before that is told: as
    /// asked, else as in production.
    pub fn log_notice_after(&self) -> Duration {
        self.log_notice_after
            .unwrap_or(crate::shell::LOG_NOTICE_AFTER)
    }

    /// The local test network, if one was given, with Tor shown as ready.
    pub fn network(&self) -> Option<std::io::Result<Network>> {
        let dir = self.network.clone()?;
        Some(transport::LocalTransport::new(dir).map(|transport| {
            let (_, tor) = tokio::sync::watch::channel(TorStatus::Ready);
            Network {
                transport: Arc::new(transport),
                tor,
            }
        }))
    }
}
