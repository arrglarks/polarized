//! The check for new versions (#474) on a member with no UI: `run` logs a
//! newer version once, on the app's schedule.

use std::time::SystemTime;

use polarized_releases::{
    CHECK_TICK, CheckFailure, Checked, Releases, ReleasesConfig, Version, release_page,
};

/// Checks when due and logs what is worth it, until aborted.
pub(crate) async fn log_new_versions(config: ReleasesConfig) {
    let mut watch = Watch::new(config, SystemTime::now());
    loop {
        match watch.check(SystemTime::now()).await {
            Some(News::Newer(line)) => warn!("{line}"),
            Some(News::Failed(failure)) => info!("couldn't check for a new version: {failure}"),
            None => {}
        }
        tokio::time::sleep(CHECK_TICK).await;
    }
}

/// What a check found that is worth logging.
#[derive(Debug, PartialEq, Eq)]
enum News {
    /// A newer version is out, in words.
    Newer(String),
    Failed(CheckFailure),
}

struct Watch {
    releases: Releases,
    /// The newest version logged.
    logged: Option<Version>,
}

impl Watch {
    fn new(config: ReleasesConfig, launched: SystemTime) -> Self {
        Self {
            releases: Releases::new(config, launched),
            logged: None,
        }
    }

    /// What to log after a check as at `at`, if one was due and there is
    /// anything to say.
    async fn check(&mut self, at: SystemTime) -> Option<News> {
        match self.releases.poll(at).await {
            Checked::NotDue | Checked::UpToDate => None,
            Checked::Newer(version)
                if (self.logged.as_ref()).is_some_and(|l| version.cmp_precedence(l).is_le()) =>
            {
                None
            }
            Checked::Newer(version) => {
                let line = format!(
                    "Polarized {version} is out; this is {}. Get it from {}",
                    self.releases.running(),
                    release_page(&version)
                );
                self.logged = Some(version);
                Some(News::Newer(line))
            }
            Checked::Failed(failure) => Some(News::Failed(failure)),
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
            Some(News::Newer(
                "Polarized 0.11.0 is out; this is 0.10.0. Get it from \
                 https://github.com/arrglarks/polarized/releases/tag/v0.11.0"
                    .into()
            ))
        );
        assert_eq!(watch.check(start + CHECK_INTERVAL).await, None);
        assert_eq!(github.requests().len(), 2);

        github.publish("v0.12.0");
        let Some(News::Newer(line)) = watch.check(start + 2 * CHECK_INTERVAL).await else {
            panic!("0.12.0 wasn't logged");
        };
        assert!(line.starts_with("Polarized 0.12.0 is out"), "{line}");

        // 0.12.0 is withdrawn: 0.11.0 is the latest again, and was logged.
        github.publish("v0.11.0");
        assert_eq!(watch.check(start + 3 * CHECK_INTERVAL).await, None);
        assert_eq!(github.requests().len(), 4);
    }

    #[tokio::test]
    async fn a_failed_check_is_told_apart_and_an_up_to_date_one_says_nothing() {
        let github = FakeGitHub::start().await;
        github.answer(FakeAnswer::Status(403));
        let start = SystemTime::now();
        let mut watch = Watch::new(github.config("0.10.0"), start);

        assert_eq!(
            watch.check(start).await,
            Some(News::Failed(CheckFailure::Status(403)))
        );

        github.publish("v0.10.0");
        assert_eq!(watch.check(start + RETRY_INTERVAL).await, None);
        assert_eq!(github.requests().len(), 2);
    }
}
