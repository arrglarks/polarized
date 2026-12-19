//! EVE-Scout's feed in the shell (#243): one fetch per installation on its
//! 5-minute tick, and its freshness in the `installation` topic for the
//! Network menu.

use std::any::Any;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use polarized_app::topic::{self, EveScoutState, FeedFailure, UtcMillis};
use polarized_app::{Login, OpenOptions, Shell, Sink, UiEvent};
use polarized_esi::fake::{MemoryKeychain, NoBrowser};
use polarized_esi::{EsiConfig, SsoConfig};
use polarized_eve_scout::POLL_INTERVAL;
use polarized_eve_scout::fake::{FakeAnswer, FakeEntry, FakeEveScout};

/// J150625, a C4.
const J150625: u32 = 31_001_827;

/// Records every push, in order.
#[derive(Default)]
struct Recorder(Mutex<Vec<(&'static str, Box<dyn Any + Send>)>>);

impl Sink for Recorder {
    fn emit<E: UiEvent>(&self, event: &E) {
        self.0
            .lock()
            .unwrap()
            .push((E::NAME, Box::new(event.clone())));
    }
}

impl Recorder {
    fn all<E: UiEvent>(&self) -> Vec<E> {
        self.0
            .lock()
            .unwrap()
            .iter()
            .filter(|(name, _)| *name == E::NAME)
            .map(|(_, value)| value.downcast_ref::<E>().unwrap().clone())
            .collect()
    }
}

/// An installation with one map, so it has a map with the import on and
/// fetches (spec #131 §1.2).
async fn open(dir: &Path, fake: &FakeEveScout) -> Shell<Recorder> {
    let shell = open_bare(dir, fake).await;
    shell.create_map("Chain".into()).await.unwrap();
    shell
}

async fn open_bare(dir: &Path, fake: &FakeEveScout) -> Shell<Recorder> {
    let login = Login {
        config: SsoConfig::eve("unused"),
        esi: EsiConfig::eve(),
        keychain: Arc::new(MemoryKeychain::default()),
        browser: Arc::new(NoBrowser),
    };
    let options = OpenOptions {
        eve_scout: fake.config(),
        ..OpenOptions::default()
    };
    Shell::open_with(dir, Recorder::default(), login, options)
        .await
        .unwrap()
}

fn now() -> SystemTime {
    let secs = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    SystemTime::UNIX_EPOCH + Duration::from_secs(secs)
}

fn feed_state<S: Sink>(shell: &Shell<S>) -> EveScoutState {
    shell.get_installation().eve_scout.state
}

/// Whether Rust says the feed is a danger.
fn danger<S: Sink>(shell: &Shell<S>) -> bool {
    shell.get_installation().eve_scout.danger
}

#[tokio::test]
async fn one_installation_fetches_once_every_5_minutes_whatever_the_number_of_maps() {
    let tmp = tempfile::tempdir().unwrap();
    let fake = FakeEveScout::start().await;
    let shell = open_bare(tmp.path(), &fake).await;
    for name in ["Home", "Corp", "Alliance"] {
        shell.create_map(name.into()).await.unwrap();
    }
    let start = now();
    fake.list(&[FakeEntry::new(1, J150625, start)], start);

    for second in (0..=(2 * POLL_INTERVAL.as_secs())).step_by(5) {
        shell
            .poll_eve_scout_at(start + Duration::from_secs(second))
            .await;
    }

    // At 0, 5 and 10 minutes.
    assert_eq!(fake.requests().len(), 3);
    let copy = shell.eve_scout_copy().expect("a good copy");
    assert_eq!(copy.entries.len(), 1);
    shell.shutdown().await;
}

#[tokio::test]
async fn the_feed_checks_until_the_first_fetch_then_shows_its_time() {
    let tmp = tempfile::tempdir().unwrap();
    let fake = FakeEveScout::start().await;
    let shell = open(tmp.path(), &fake).await;
    assert_eq!(feed_state(&shell), EveScoutState::Checking);
    assert!(!danger(&shell));

    let at = now();
    fake.list(&[FakeEntry::new(1, J150625, at)], at);
    shell.poll_eve_scout_at(at).await;

    let fresh = EveScoutState::Fresh {
        fetched_at: UtcMillis::from(at),
    };
    assert_eq!(feed_state(&shell), fresh);
    assert!(!danger(&shell));
    let pushed = shell.sink().all::<topic::Installation>();
    assert_eq!(
        pushed.last().map(|i| i.eve_scout.state.clone()),
        Some(fresh)
    );
    shell.shutdown().await;
}

#[tokio::test]
async fn the_feed_says_not_reached_when_the_first_fetch_fails() {
    let tmp = tempfile::tempdir().unwrap();
    let fake = FakeEveScout::start().await;
    let shell = open(tmp.path(), &fake).await;
    fake.answer(FakeAnswer::Hang);

    shell.poll_eve_scout_at(now()).await;

    assert_eq!(
        feed_state(&shell),
        EveScoutState::NotReached {
            failure: FeedFailure::TimedOut
        }
    );
    assert!(danger(&shell));
    shell.shutdown().await;
}

#[tokio::test]
async fn the_feed_turns_stale_after_2_missed_polls_and_clears_on_the_next_good_fetch() {
    let tmp = tempfile::tempdir().unwrap();
    let fake = FakeEveScout::start().await;
    let shell = open(tmp.path(), &fake).await;
    let start = now();
    fake.list(&[FakeEntry::new(1, J150625, start)], start);
    shell.poll_eve_scout_at(start).await;

    fake.answer(FakeAnswer::Body {
        body: "<html>".into(),
        expires: Some(start),
    });
    shell.poll_eve_scout_at(start + POLL_INTERVAL).await;
    assert_eq!(
        feed_state(&shell),
        EveScoutState::Fresh {
            fetched_at: UtcMillis::from(start)
        }
    );
    assert!(!danger(&shell), "one missed poll isn't a danger");
    shell.poll_eve_scout_at(start + 2 * POLL_INTERVAL).await;
    assert_eq!(
        feed_state(&shell),
        EveScoutState::Stale {
            fetched_at: UtcMillis::from(start),
            failure: FeedFailure::Junk,
        }
    );
    assert!(danger(&shell));

    let later = start + 3 * POLL_INTERVAL;
    fake.list(&[FakeEntry::new(1, J150625, later)], later);
    shell.poll_eve_scout_at(later).await;
    assert_eq!(
        feed_state(&shell),
        EveScoutState::Fresh {
            fetched_at: UtcMillis::from(later)
        }
    );
    assert!(!danger(&shell), "cleared by the next good fetch");
    shell.shutdown().await;
}

#[tokio::test]
async fn with_every_map_off_the_installation_makes_no_fetch_until_one_turns_on() {
    let tmp = tempfile::tempdir().unwrap();
    let fake = FakeEveScout::start().await;
    let shell = open_bare(tmp.path(), &fake).await;
    let home = shell.create_map("Home".into()).await.unwrap();
    let corp = shell.create_map("Corp".into()).await.unwrap();
    let start = now();
    fake.list(&[FakeEntry::new(1, J150625, start)], start);
    shell
        .set_eve_scout_import(home.clone(), false)
        .await
        .unwrap();
    shell
        .set_eve_scout_import(corp.clone(), false)
        .await
        .unwrap();

    for second in 0..3 {
        shell
            .poll_eve_scout_at(start + Duration::from_secs(second))
            .await;
    }
    assert!(fake.requests().is_empty(), "no fetch with every map off");
    assert_eq!(feed_state(&shell), EveScoutState::Checking);

    shell.set_eve_scout_import(corp, true).await.unwrap();
    shell
        .poll_eve_scout_at(start + Duration::from_secs(3))
        .await;
    assert_eq!(fake.requests().len(), 1, "fetches on the next tick");
    shell.shutdown().await;
}

#[tokio::test]
async fn an_installation_with_no_map_makes_no_fetch() {
    let tmp = tempfile::tempdir().unwrap();
    let fake = FakeEveScout::start().await;
    let shell = open_bare(tmp.path(), &fake).await;

    shell.poll_eve_scout_at(now()).await;

    assert!(fake.requests().is_empty());
    shell.shutdown().await;
}
