//! The update check in the shell (#474): the `installation` topic says
//! which newer version is out, until the user dismisses that version, and
//! the check can be switched off.

mod common;

use std::path::Path;
use std::time::{Duration, SystemTime};

use common::{Recorder, offline_login};
use polarized_app::topic::{self, NewVersion};
use polarized_app::{ErrorKind, OpenOptions, Shell};
use polarized_releases::fake::{FakeAnswer, FakeGitHub, release};
use polarized_releases::{CHECK_INTERVAL, RETRY_INTERVAL};

/// An installation of version 0.10.0.
async fn open(dir: &Path, github: &FakeGitHub) -> Shell<Recorder> {
    let options = OpenOptions {
        releases: github.config("0.10.0"),
        ..OpenOptions::default()
    };
    Shell::open_with(dir, Recorder::default(), offline_login(), options)
        .await
        .unwrap()
}

/// The version the UI announces, if any.
fn announced(shell: &Shell<Recorder>) -> Option<String> {
    shell
        .get_installation()
        .updates
        .new_version
        .map(|new| new.version)
}

fn soon() -> SystemTime {
    SystemTime::now() + Duration::from_secs(1)
}

#[tokio::test]
async fn a_newer_release_is_announced_with_the_version_that_runs() {
    let tmp = tempfile::tempdir().unwrap();
    let github = FakeGitHub::start().await;
    github.publish("v0.11.0");
    let shell = open(tmp.path(), &github).await;
    assert!(shell.get_installation().updates.check);
    assert_eq!(announced(&shell), None);

    let start = soon();
    shell.check_for_updates_at(start).await;

    let new = NewVersion {
        version: "0.11.0".into(),
        running: "0.10.0".into(),
    };
    assert_eq!(
        shell.get_installation().updates.new_version,
        Some(new.clone())
    );
    let pushed = shell.sink().all::<topic::Installation>();
    assert_eq!(pushed.len(), 1);
    assert_eq!(pushed[0].updates.new_version, Some(new));

    // The next day's check finds the same one: nothing new to say.
    shell.check_for_updates_at(start + CHECK_INTERVAL).await;
    assert_eq!(github.requests().len(), 2);
    assert_eq!(shell.sink().all::<topic::Installation>().len(), 1);

    // A still newer one takes its place.
    github.publish("v0.12.0");
    shell.check_for_updates_at(start + 2 * CHECK_INTERVAL).await;
    assert_eq!(announced(&shell).as_deref(), Some("0.12.0"));
    shell.shutdown().await;
}

#[tokio::test]
async fn an_up_to_date_app_and_a_failed_check_say_nothing() {
    let tmp = tempfile::tempdir().unwrap();
    let github = FakeGitHub::start().await;
    github.publish("v0.10.0");
    let shell = open(tmp.path(), &github).await;
    let start = soon();
    shell.check_for_updates_at(start).await;
    github.answer(FakeAnswer::Status(403));
    shell.check_for_updates_at(start + CHECK_INTERVAL).await;

    assert_eq!(github.requests().len(), 2);
    assert_eq!(announced(&shell), None);
    assert!(shell.sink().all::<topic::Installation>().is_empty());
    assert!(shell.sink().all::<topic::Notice>().is_empty());

    // A failed check doesn't take back what an earlier one found.
    github.publish("v0.11.0");
    let retried = start + CHECK_INTERVAL + RETRY_INTERVAL;
    shell.check_for_updates_at(retried).await;
    github.answer(FakeAnswer::Status(403));
    shell.check_for_updates_at(retried + CHECK_INTERVAL).await;
    assert_eq!(announced(&shell).as_deref(), Some("0.11.0"));
    shell.shutdown().await;
}

#[tokio::test]
async fn a_dismissed_version_stays_dismissed_after_a_restart_and_a_later_one_is_announced() {
    let tmp = tempfile::tempdir().unwrap();
    let github = FakeGitHub::start().await;
    github.publish("v0.11.0");
    let shell = open(tmp.path(), &github).await;
    shell.check_for_updates_at(soon()).await;

    shell.dismiss_new_version("0.11.0".into()).await.unwrap();

    assert_eq!(announced(&shell), None);
    let pushed = shell.sink().last::<topic::Installation>().unwrap();
    assert_eq!(pushed.updates.new_version, None);
    shell.shutdown().await;
    drop(shell);

    let shell = open(tmp.path(), &github).await;
    let start = soon();
    shell.check_for_updates_at(start).await;
    assert_eq!(github.requests().len(), 2);
    assert_eq!(announced(&shell), None);

    github.publish("v0.11.1");
    shell.check_for_updates_at(start + CHECK_INTERVAL).await;
    assert_eq!(announced(&shell).as_deref(), Some("0.11.1"));
    shell.shutdown().await;
}

#[tokio::test]
async fn dismissing_a_version_leaves_a_newer_one_that_took_its_place() {
    let tmp = tempfile::tempdir().unwrap();
    let github = FakeGitHub::start().await;
    github.publish("v0.12.0");
    let shell = open(tmp.path(), &github).await;
    shell.check_for_updates_at(soon()).await;

    shell.dismiss_new_version("0.11.0".into()).await.unwrap();

    assert_eq!(announced(&shell).as_deref(), Some("0.12.0"));
    let refused = shell.dismiss_new_version("later".into()).await.unwrap_err();
    assert_eq!(refused.kind, ErrorKind::InvalidArgument);
    shell.shutdown().await;
}

#[tokio::test]
async fn switched_off_nothing_is_asked_or_announced_also_after_a_restart() {
    let tmp = tempfile::tempdir().unwrap();
    let github = FakeGitHub::start().await;
    github.publish("v0.11.0");
    let shell = open(tmp.path(), &github).await;
    let start = soon();
    shell.check_for_updates_at(start).await;
    assert_eq!(announced(&shell).as_deref(), Some("0.11.0"));

    shell.set_update_check(false).await.unwrap();

    let pushed = shell.sink().last::<topic::Installation>().unwrap();
    assert!(!pushed.updates.check);
    assert_eq!(pushed.updates.new_version, None);
    shell.check_for_updates_at(start + CHECK_INTERVAL).await;
    assert_eq!(github.requests().len(), 1);
    shell.shutdown().await;
    drop(shell);

    let shell = open(tmp.path(), &github).await;
    assert!(!shell.get_installation().updates.check);
    shell.check_for_updates_at(soon()).await;
    assert_eq!(github.requests().len(), 1);
    shell.shutdown().await;
}

#[tokio::test]
async fn switched_on_again_it_checks_right_away() {
    let tmp = tempfile::tempdir().unwrap();
    let github = FakeGitHub::start().await;
    github.publish("v0.10.0");
    let shell = open(tmp.path(), &github).await;
    let start = soon();
    shell.check_for_updates_at(start).await;
    shell.set_update_check(false).await.unwrap();
    github.publish("v0.11.0");

    shell.set_update_check(true).await.unwrap();
    shell
        .check_for_updates_at(start + Duration::from_secs(1))
        .await;

    assert_eq!(announced(&shell).as_deref(), Some("0.11.0"));
    shell.shutdown().await;
}

#[tokio::test]
async fn an_answer_that_arrives_after_switching_off_is_not_announced() {
    let tmp = tempfile::tempdir().unwrap();
    let github = FakeGitHub::start().await;
    let late = Duration::from_millis(200);
    github.answer(FakeAnswer::Late(late, release("v0.11.0")));
    let shell = open(tmp.path(), &github).await;
    let start = soon();
    // The first check is under way as the switch goes off.
    tokio::join!(shell.check_for_updates_at(start), async {
        while github.requests().is_empty() {
            tokio::task::yield_now().await;
        }
        shell.set_update_check(false).await.unwrap();
    });
    assert_eq!(announced(&shell), None);
    let pushed = shell.sink().all::<topic::Installation>();
    assert!(pushed.iter().all(|i| i.updates.new_version.is_none()));
    shell.shutdown().await;
}
