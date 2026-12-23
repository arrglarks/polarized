//! The update check against a fake GitHub: what counts as a newer version,
//! when it asks, and what it sends.

use std::time::{Duration, SystemTime};

use polarized_releases::fake::{FakeAnswer, FakeGitHub};
use polarized_releases::{CheckFailure, Checked, Releases, ReleasesConfig, Version, release_page};

const SECOND: Duration = Duration::from_secs(1);
const HOUR: Duration = Duration::from_secs(3600);

/// What one check finds when `running` runs and `tag` is the latest release.
async fn check(running: &str, tag: &str) -> Checked {
    let github = FakeGitHub::start().await;
    github.publish(tag);
    let now = SystemTime::now();
    Releases::new(github.config(running), now).poll(now).await
}

fn newer(version: &str) -> Checked {
    Checked::Newer(Version::parse(version).unwrap())
}

#[tokio::test]
async fn a_later_release_is_newer() {
    assert_eq!(check("0.10.0", "v0.11.0").await, newer("0.11.0"));
    // As versions, not as text.
    assert_eq!(check("0.9.1", "v0.10.0").await, newer("0.10.0"));
    assert_eq!(check("0.10.0-rc.1", "v0.10.0").await, newer("0.10.0"));
}

#[tokio::test]
async fn the_same_or_an_earlier_release_is_not() {
    assert_eq!(check("0.10.0", "v0.10.0").await, Checked::UpToDate);
    assert_eq!(check("0.10.0", "v0.9.1").await, Checked::UpToDate);
    // Build metadata doesn't make a version newer.
    assert_eq!(check("0.10.0", "v0.10.0+2").await, Checked::UpToDate);
}

#[tokio::test]
async fn an_unexpected_answer_is_a_failed_check() {
    let junk = Checked::Failed(CheckFailure::Junk);
    assert_eq!(check("0.10.0", "nightly").await, junk);
    assert_eq!(check("0.10.0", "0.11.0").await, junk);
    assert_eq!(check("0.10.0", "v0.11").await, junk);

    let github = FakeGitHub::start().await;
    let now = SystemTime::now();
    for (answer, failure) in [
        (FakeAnswer::Body("<html>".into()), CheckFailure::Junk),
        (FakeAnswer::Body("{}".into()), CheckFailure::Junk),
        (FakeAnswer::Status(403), CheckFailure::Status(403)),
        (FakeAnswer::Status(404), CheckFailure::Status(404)),
        (FakeAnswer::Hang, CheckFailure::TimedOut),
    ] {
        github.answer(answer);
        let releases = Releases::new(github.config("0.10.0"), now);
        assert_eq!(releases.poll(now).await, Checked::Failed(failure));
    }

    let mut config = github.config("0.10.0");
    drop(github);
    config.base_url = "http://127.0.0.1:9/".parse().unwrap();
    // Windows tries a refused connection again for about two seconds.
    config.timeout = 30 * SECOND;
    assert_eq!(
        Releases::new(config, now).poll(now).await,
        Checked::Failed(CheckFailure::Unreachable)
    );
}

#[tokio::test]
async fn it_asks_30_seconds_after_launch_and_then_every_24_hours() {
    let github = FakeGitHub::start().await;
    github.publish("v0.11.0");
    let config = ReleasesConfig {
        first_check_after: ReleasesConfig::github().first_check_after,
        ..github.config("0.10.0")
    };
    let launched = SystemTime::now();
    let releases = Releases::new(config, launched);

    let mut asked = Vec::new();
    for at in [
        Duration::ZERO,
        29 * SECOND,
        30 * SECOND,
        31 * SECOND,
        24 * HOUR,
        24 * HOUR + 30 * SECOND,
        24 * HOUR + 31 * SECOND,
        // Asleep for days: one check, not one for each day.
        100 * HOUR,
        100 * HOUR + SECOND,
    ] {
        if releases.poll(launched + at).await != Checked::NotDue {
            asked.push(at);
        }
    }

    assert_eq!(asked, [30 * SECOND, 24 * HOUR + 30 * SECOND, 100 * HOUR]);
    assert_eq!(github.requests().len(), 3);
}

#[tokio::test]
async fn a_failed_check_is_tried_again_after_an_hour() {
    let github = FakeGitHub::start().await;
    github.answer(FakeAnswer::Status(503));
    let start = SystemTime::now();
    let releases = Releases::new(github.config("0.10.0"), start);
    assert!(matches!(releases.poll(start).await, Checked::Failed(_)));
    github.publish("v0.11.0");

    assert_eq!(releases.poll(start + HOUR - SECOND).await, Checked::NotDue);
    assert_eq!(releases.poll(start + HOUR).await, newer("0.11.0"));
}

#[tokio::test]
async fn a_clock_set_back_does_not_hold_checks_up() {
    let github = FakeGitHub::start().await;
    github.publish("v0.10.0");
    // The clock is a year ahead at first, then set right.
    let right = SystemTime::now();
    let ahead = right + 365 * 24 * HOUR;
    let releases = Releases::new(github.config("0.10.0"), ahead);
    assert_eq!(releases.poll(ahead).await, Checked::UpToDate);
    // A small correction right after a check brings no second one.
    assert_eq!(releases.poll(ahead - SECOND).await, Checked::NotDue);

    assert_eq!(releases.poll(right).await, Checked::UpToDate);
    assert_eq!(releases.poll(right + SECOND).await, Checked::NotDue);
}

#[tokio::test]
async fn it_can_be_made_due_at_once() {
    let github = FakeGitHub::start().await;
    github.publish("v0.10.0");
    let start = SystemTime::now();
    let releases = Releases::new(github.config("0.10.0"), start);
    assert_eq!(releases.poll(start).await, Checked::UpToDate);
    github.publish("v0.11.0");

    releases.check_now();

    assert_eq!(releases.poll(start + SECOND).await, newer("0.11.0"));
    assert_eq!(releases.poll(start + 2 * SECOND).await, Checked::NotDue);
}

#[tokio::test]
async fn the_request_says_only_that_polarized_asks() {
    let github = FakeGitHub::start().await;
    let now = SystemTime::now();
    Releases::new(github.config("0.10.0"), now).poll(now).await;

    let requests = github.requests();
    assert_eq!(requests.len(), 1);
    let request = &requests[0];
    assert_eq!(request.method, "GET");
    assert_eq!(request.target, "/repos/arrglarks/polarized/releases/latest");
    assert_eq!(
        request.header("user-agent"),
        Some(polarized_esi::USER_AGENT)
    );
    let mut names: Vec<_> = request.headers.iter().map(|(n, _)| n.as_str()).collect();
    names.sort_unstable();
    assert_eq!(names, ["accept", "host", "user-agent"]);
}

#[test]
fn the_real_config_asks_github_about_the_version_that_runs() {
    let config = ReleasesConfig::github();
    assert_eq!(config.base_url.as_str(), "https://api.github.com/");
    assert_eq!(config.running.to_string(), env!("CARGO_PKG_VERSION"));
}

#[test]
fn a_releases_page_is_its_tags_on_polarizeds_repository() {
    assert_eq!(
        release_page(&Version::parse("0.11.0").unwrap()).as_str(),
        "https://github.com/arrglarks/polarized/releases/tag/v0.11.0"
    );
}
