//! The check for new versions (#474) on a member with no UI: `run` logs a
//! newer version once, on the app's schedule.

use std::time::SystemTime;

use polarized_releases::{Checked, POLL_TICK, Releases, ReleasesConfig, Version, release_page};

use crate::log::{self, Level};

/// Checks when due and logs what is worth it, until aborted.
pub(crate) async fn log_new_versions(config: ReleasesConfig) {
    let mut watch = Watch::new(config, SystemTime::now());
    loop {
        if let Some((level, line)) = watch.check(SystemTime::now()).await {
            log::write(level, format_args!("{line}"));
        }
        tokio::time::sleep(POLL_TICK).await;
    }
}

struct Watch {
    releases: Releases,
    /// The newer version last logged.
    logged: Option<Version>,
}

impl Watch {
    fn new(config: ReleasesConfig, launched: SystemTime) -> Self {
        Self {
            releases: Releases::new(config, launched),
            logged: None,
        }
    }

    /// The line to log after a check as at `at`, if one was due and there
    /// is anything to say.
    async fn check(&mut self, at: SystemTime) -> Option<(Level, String)> {
        match self.releases.poll(at).await {
            Checked::NotDue | Checked::UpToDate => None,
            Checked::Newer(version) if self.logged.as_ref() == Some(&version) => None,
            Checked::Newer(version) => {
                let line = format!(
                    "Polarized {version} is out; this is {}. Get it from {}",
                    self.releases.running(),
                    release_page(&version)
                );
                self.logged = Some(version);
                Some((Level::Warn, line))
            }
            Checked::Failed(failure) => Some((
                Level::Info,
                format!("couldn't check for a new version: {failure}"),
            )),
        }
    }
}

#[cfg(test)]
mod tests {
    use polarized_releases::fake::{FakeAnswer, FakeGitHub};
    use polarized_releases::{CHECK_INTERVAL, RETRY_INTERVAL};

    use super::*;

    #[tokio::test]
    async fn each_newer_version_is_logged_once_as_a_warning_with_its_page() {
        let github = FakeGitHub::start().await;
        github.publish("v0.11.0");
        let start = SystemTime::now();
        let mut watch = Watch::new(github.config("0.10.0"), start);

        assert_eq!(
            watch.check(start).await,
            Some((
                Level::Warn,
                "Polarized 0.11.0 is out; this is 0.10.0. Get it from \
                 https://github.com/arrglarks/polarized/releases/tag/v0.11.0"
                    .into()
            ))
        );
        assert_eq!(watch.check(start + CHECK_INTERVAL).await, None);
        assert_eq!(github.requests().len(), 2);

        github.publish("v0.12.0");
        let (_, line) = watch.check(start + 2 * CHECK_INTERVAL).await.unwrap();
        assert!(line.starts_with("Polarized 0.12.0 is out"), "{line}");
    }

    #[tokio::test]
    async fn a_failed_check_is_only_information_and_an_up_to_date_one_is_nothing() {
        let github = FakeGitHub::start().await;
        github.answer(FakeAnswer::Status(403));
        let start = SystemTime::now();
        let mut watch = Watch::new(github.config("0.10.0"), start);

        let (level, _) = watch.check(start).await.unwrap();
        assert_eq!(level, Level::Info);

        github.publish("v0.10.0");
        assert_eq!(watch.check(start + RETRY_INTERVAL).await, None);
        assert_eq!(github.requests().len(), 2);
    }
}
