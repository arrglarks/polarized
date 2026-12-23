//! Polarized's update check (#474): whether GitHub has a newer published
//! release than the version that runs. The app and `polarized-headless`
//! share it; neither downloads or installs anything.
//!
//! # Use
//!
//! An installation has one [`Releases`]. Call [`Releases::poll`] often
//! (every [`CHECK_TICK`] suits): it asks GitHub only when a check is due,
//! [`ReleasesConfig::first_check_after`] after launch, then every
//! [`CHECK_INTERVAL`], or [`RETRY_INTERVAL`] after a failed one. Due times
//! are by the wall clock, so time asleep counts, and a clock set back doesn't
//! hold a check up.
//!
//! # The request
//!
//! One `GET https://api.github.com/repos/arrglarks/polarized/releases/latest`
//! with no token, over the clear net, with `polarized-esi`'s HTTP setup and
//! user agent. It says nothing about any map, member or character. GitHub
//! leaves drafts and pre-releases out of it.

use std::fmt;
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, SystemTime};

use reqwest::header::ACCEPT;
pub use semver::Version;
use serde::Deserialize;
use url::Url;

#[cfg(feature = "fake")]
pub mod fake;

/// The latest release's route, under [`ReleasesConfig::base_url`].
pub const LATEST_PATH: &str = "repos/arrglarks/polarized/releases/latest";

/// How long after a check that got an answer the next one is due.
pub const CHECK_INTERVAL: Duration = Duration::from_secs(24 * 3600);

/// How long after a failed check it is tried again.
pub const RETRY_INTERVAL: Duration = Duration::from_secs(3600);

/// How often to call [`Releases::poll`].
pub const CHECK_TICK: Duration = Duration::from_secs(1);

/// Where GitHub is, when to ask it first, and what its answer is compared
/// with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleasesConfig {
    /// The root the route hangs off, ending in `/`.
    pub base_url: Url,
    /// How long a check may take before it fails as timed out.
    pub timeout: Duration,
    /// How long after launch the first check is due.
    pub first_check_after: Duration,
    /// The version that runs.
    pub running: Version,
}

impl ReleasesConfig {
    /// The real GitHub, and this build's version.
    pub fn github() -> Self {
        Self {
            base_url: Url::parse("https://api.github.com/").expect("a valid built-in URL"),
            timeout: Duration::from_secs(30),
            first_check_after: Duration::from_secs(30),
            running: Version::parse(env!("CARGO_PKG_VERSION")).expect("Cargo versions are semver"),
        }
    }
}

/// Why a check failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CheckFailure {
    /// No answer in time.
    TimedOut,
    /// No answer: the connection failed.
    Unreachable,
    /// A non-2xx status, such as 403 when rate-limited.
    Status(u16),
    /// The body isn't a release tagged `v<version>`.
    Junk,
}

impl fmt::Display for CheckFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TimedOut => f.write_str("GitHub timed out"),
            Self::Unreachable => f.write_str("GitHub couldn't be reached"),
            Self::Status(code) => write!(f, "GitHub returned HTTP {code}"),
            Self::Junk => f.write_str("GitHub returned junk"),
        }
    }
}

/// What one [`Releases::poll`] did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Checked {
    /// No check was due: nothing was asked.
    NotDue,
    /// The latest release is the version that runs, or an earlier one.
    UpToDate,
    /// The latest release is this version, newer than the one that runs.
    Newer(Version),
    Failed(CheckFailure),
}

/// The installation's update check, on its schedule.
pub struct Releases {
    config: ReleasesConfig,
    http: reqwest::Client,
    /// When the next check is due.
    due: Mutex<SystemTime>,
}

impl Releases {
    /// For an installation launched at `launched`.
    pub fn new(config: ReleasesConfig, launched: SystemTime) -> Self {
        Self {
            http: polarized_esi::http_client(config.timeout),
            due: Mutex::new(launched + config.first_check_after),
            config,
        }
    }

    /// The version that runs.
    pub fn running(&self) -> &Version {
        &self.config.running
    }

    /// Makes a check due at once.
    pub fn check_now(&self) {
        *self.due() = SystemTime::UNIX_EPOCH;
    }

    /// Asks GitHub for the latest release if a check is due at `at`.
    pub async fn poll(&self, at: SystemTime) -> Checked {
        {
            let mut due = self.due();
            // Due further off than any check is ever set: the clock was ahead
            // when it was, and has been set back since.
            let clock_set_back = *due > at + CHECK_INTERVAL + RETRY_INTERVAL;
            if at < *due && !clock_set_back {
                return Checked::NotDue;
            }
            // Until an answer says otherwise.
            *due = at + RETRY_INTERVAL;
        }
        match self.latest().await {
            Ok(latest) => {
                *self.due() = at + CHECK_INTERVAL;
                if latest.cmp_precedence(&self.config.running).is_gt() {
                    Checked::Newer(latest)
                } else {
                    Checked::UpToDate
                }
            }
            Err(failure) => Checked::Failed(failure),
        }
    }

    async fn latest(&self) -> Result<Version, CheckFailure> {
        let url = self
            .config
            .base_url
            .join(LATEST_PATH)
            .expect("a valid route");
        let response = self
            .http
            .get(url)
            .header(ACCEPT, "application/vnd.github+json")
            .send()
            .await
            .map_err(failure)?;
        let status = response.status();
        if !status.is_success() {
            return Err(CheckFailure::Status(status.as_u16()));
        }
        let body = response.bytes().await.map_err(failure)?;
        let release: Release = serde_json::from_slice(&body).map_err(|_| CheckFailure::Junk)?;
        release
            .tag_name
            .strip_prefix('v')
            .and_then(|version| Version::parse(version).ok())
            .ok_or(CheckFailure::Junk)
    }

    fn due(&self) -> MutexGuard<'_, SystemTime> {
        self.due.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// The page of `version`'s release on Polarized's repository. It is built
/// here, never taken from GitHub's answer.
pub fn release_page(version: &Version) -> Url {
    let page = format!("{}/releases/tag/v{version}", env!("CARGO_PKG_REPOSITORY"));
    Url::parse(&page).expect("a version is valid in a URL")
}

/// A release as GitHub sends it: only the field the check uses.
#[derive(Deserialize)]
struct Release {
    tag_name: String,
}

fn failure(e: reqwest::Error) -> CheckFailure {
    if e.is_timeout() {
        CheckFailure::TimedOut
    } else if e.is_decode() || e.is_body() {
        CheckFailure::Junk
    } else {
        CheckFailure::Unreachable
    }
}
