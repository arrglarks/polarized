//! How the reading of zKillboard's feed is going, as the `kills` topic says
//! for the Network menu (spec #382 §10). Whole shells against a fake
//! zKillboard.

mod common;

use std::time::{Duration, SystemTime};

use common::{Recorder, eventually, offline_login};
use polarized_app::topic::{FeedFailure, KillFeed, KillFeedState, Kills, UiMapId, UtcMillis};
use polarized_app::{OpenOptions, Shell};
use polarized_zkillboard::fake::{FAKE_TIMEOUT, FakeAnswer, FakeKill, FakeZkillboard};

const J150625: u32 = 31_001_827;
const JITA: u32 = 30_000_142;

const SECOND: Duration = Duration::from_secs(1);
const MINUTE: Duration = Duration::from_secs(60);

/// One installation, offline, that reads a fake zKillboard.
struct Setup {
    zkillboard: FakeZkillboard,
    shell: Shell<Recorder>,
    /// The time the next read is made at.
    at: SystemTime,
    _dir: tempfile::TempDir,
}

impl Setup {
    async fn new() -> Self {
        Self::waiting(FAKE_TIMEOUT).await
    }

    /// One that waits for an answer for `timeout`.
    async fn waiting(timeout: Duration) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let zkillboard = FakeZkillboard::start().await;
        let mut config = zkillboard.config();
        config.timeout = timeout;
        let options = OpenOptions {
            zkillboard: Some(config),
            combine_window: Duration::from_millis(1),
            ..OpenOptions::default()
        };
        let sink = Recorder::default();
        let shell = Shell::open_with(dir.path(), sink, offline_login(), options)
            .await
            .unwrap();
        // In whole seconds, as zKillboard gives times.
        let since_epoch = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH);
        let at = SystemTime::UNIX_EPOCH + Duration::from_secs(since_epoch.unwrap().as_secs());
        Self {
            zkillboard,
            shell,
            at,
            _dir: dir,
        }
    }

    /// The same, with a map: J150625 is on it.
    async fn with_map() -> (Self, UiMapId) {
        let setup = Self::new().await;
        let map = setup.shell.create_map("Home".into()).await.unwrap();
        setup.shell.add_home(map.clone(), J150625).await.unwrap();
        (setup, map)
    }

    /// Publishes a kill in Jita, which isn't on the map, uploaded this long
    /// ago. Gives when it happened: 3 minutes before.
    fn publish(&self, id: u64, uploaded: Duration) -> UtcMillis {
        let kill = FakeKill::new(id, JITA, self.at - uploaded);
        let killed_at = kill.killed_at;
        self.zkillboard.publish(kill);
        killed_at.into()
    }

    /// Reads once.
    async fn step(&mut self) {
        self.shell.read_kills_at(self.at).await;
        self.at += SECOND;
    }

    /// Reads, a second at a time, until the feed is in a state that `is`
    /// what the test waits for, and gives what was then pushed.
    async fn read_until(&mut self, what: &str, is: impl Fn(&KillFeedState) -> bool) -> KillFeed {
        for _ in 0..120 {
            self.step().await;
            let feed = self.shell.get_kills().feed;
            if is(&feed.state) {
                return self.pushed(feed).await;
            }
        }
        panic!("never {what}: {:?}", self.shell.get_kills().feed);
    }

    /// Waits until `feed` is what was pushed last.
    async fn pushed(&self, feed: KillFeed) -> KillFeed {
        eventually(&format!("a push of {feed:?}"), || async {
            (self.shell.sink().last::<Kills>()?.feed == feed).then_some(())
        })
        .await;
        feed
    }

    /// Whether `then` is `wait` from now, but for the time requests took.
    fn is_in(&self, wait: Duration, then: UtcMillis) -> bool {
        let expected = UtcMillis::from(self.at + wait).0;
        (expected - 5_000..=expected + 5_000).contains(&then.0)
    }
}

fn reading(state: &KillFeedState) -> bool {
    matches!(state, KillFeedState::Reading { .. })
}

#[tokio::test]
async fn it_reads_and_says_when_the_latest_kill_anywhere_was() {
    let (mut setup, _) = Setup::with_map().await;
    let latest = setup.publish(1, SECOND);

    let feed = setup.read_until("reading", reading).await;

    let latest_at = Some(latest);
    assert_eq!(feed.state, KillFeedState::Reading { latest_at });
    assert!(!feed.danger);
    assert_eq!(setup.shell.get_kills().systems, [], "Jita isn't on the map");

    // Every one of them can get too old.
    setup.shell.age_kills_at(setup.at + 181 * MINUTE);
    let state = KillFeedState::Reading { latest_at: None };
    let danger = false;
    setup.pushed(KillFeed { state, danger }).await;
    setup.shell.shutdown().await;
}

#[tokio::test]
async fn without_a_map_it_says_nothing_is_read() {
    let setup = Setup::new().await;
    let no_map = KillFeed {
        state: KillFeedState::NoMap,
        danger: false,
    };
    assert_eq!(setup.shell.get_kills().feed, no_map);

    let map = setup.shell.create_map("Home".into()).await.unwrap();
    let minutes_to_go = None;
    let starting = KillFeed {
        state: KillFeedState::CatchingUp { minutes_to_go },
        danger: false,
    };
    setup.pushed(starting).await;

    // Whatever went wrong with a map, without one nothing is wrong.
    setup.zkillboard.answer(FakeAnswer::Status(503));
    setup.shell.read_kills_at(setup.at).await;
    assert!(setup.shell.get_kills().feed.danger);
    setup.shell.leave_map(map).await.unwrap();
    setup.pushed(no_map).await;
    setup.shell.shutdown().await;
}

#[tokio::test]
async fn three_hours_behind_it_says_how_far_it_still_has_to_go() {
    let (mut setup, _) = Setup::with_map().await;
    // What was uploaded when goes by zKillboard's clock.
    setup.zkillboard.set_clock(setup.at);
    let mut latest = None;
    for (id, uploaded) in (1..).zip([170, 100, 100, 100, 30, 0]) {
        // A few seconds apart: what is left goes up to whole minutes.
        let seconds = Duration::from_secs(10 * id);
        latest = Some(setup.publish(id, uploaded * MINUTE + 60 * SECOND - seconds));
    }

    let mut states = Vec::new();
    while !states.last().is_some_and(reading) {
        assert!(states.len() < 20, "{states:?}");
        setup.step().await;
        let feed = setup.shell.get_kills().feed;
        assert!(!feed.danger, "{feed:?}");
        if states.last() != Some(&feed.state) {
            states.push(setup.pushed(feed).await.state);
        }
    }

    let catching_up = |minutes_to_go| KillFeedState::CatchingUp { minutes_to_go };
    // One state for the three within a minute, though each was a later kill.
    let expected = [
        catching_up(None),
        catching_up(Some(171)),
        catching_up(Some(101)),
        catching_up(Some(31)),
        KillFeedState::Reading { latest_at: latest },
    ];
    assert_eq!(states, expected);
    setup.shell.shutdown().await;
}

#[tokio::test]
async fn unreachable_it_says_why_and_when_it_tries_again_until_it_works() {
    let (mut setup, _) = Setup::with_map().await;
    let latest_at = Some(setup.publish(1, SECOND));
    setup.read_until("reading", reading).await;

    // Each failure doubles the wait.
    let failures = [
        (FakeAnswer::Hang, FeedFailure::TimedOut, 6),
        (
            FakeAnswer::Status(503),
            FeedFailure::Status { code: 503 },
            12,
        ),
        (
            FakeAnswer::Body("a login page".into()),
            FeedFailure::Junk,
            24,
        ),
    ];
    for (answer, why, wait) in failures {
        setup.zkillboard.answer(answer);
        let feed = setup
            .read_until("failing", |state| {
                matches!(state, KillFeedState::NotReached { failure, .. } if *failure == why)
            })
            .await;
        let KillFeedState::NotReached {
            latest_at: shown,
            retry_at,
            ..
        } = feed.state
        else {
            unreachable!()
        };
        assert_eq!(shown, latest_at);
        assert!(setup.is_in(Duration::from_secs(wait), retry_at));
        assert!(feed.danger);
    }

    setup.zkillboard.recover();
    let feed = setup.read_until("reading again", reading).await;
    assert_eq!(feed.state, KillFeedState::Reading { latest_at });
    assert!(!feed.danger);
    setup.shell.shutdown().await;
}

#[tokio::test]
async fn never_reached_it_has_no_latest_kill() {
    // Windows takes about 2 s to give up on a refused connection.
    let mut setup = Setup::waiting(10 * SECOND).await;
    setup.shell.create_map("Home".into()).await.unwrap();
    // Nothing listens there any more.
    setup.zkillboard = FakeZkillboard::start().await;

    let feed = setup
        .read_until("failing", |state| {
            matches!(state, KillFeedState::NotReached { .. })
        })
        .await;

    let KillFeedState::NotReached {
        latest_at, failure, ..
    } = feed.state
    else {
        unreachable!()
    };
    assert_eq!((latest_at, failure), (None, FeedFailure::Unreachable));
    setup.shell.shutdown().await;
}

#[tokio::test]
async fn blocked_it_says_how_long_and_whether_zkillboard_asked_for_it() {
    let refused = |status| FakeAnswer::Blocked {
        status,
        retry_after: "600".into(),
    };
    let hour = 60 * MINUTE;
    let answers = [
        (refused(429), 10 * MINUTE, true),
        (refused(403), 10 * MINUTE, true),
        (FakeAnswer::Status(429), hour, false),
        (FakeAnswer::Status(403), hour, false),
    ];
    for (answer, wait, by_zkillboard) in answers {
        let (mut setup, _) = Setup::with_map().await;
        let latest_at = Some(setup.publish(1, SECOND));
        setup.read_until("reading", reading).await;

        setup.zkillboard.answer(answer.clone());
        let feed = setup
            .read_until("blocked", |state| {
                matches!(state, KillFeedState::Blocked { .. })
            })
            .await;
        let KillFeedState::Blocked {
            latest_at: shown,
            until,
            asked,
        } = feed.state
        else {
            unreachable!()
        };
        assert_eq!((shown, asked), (latest_at, by_zkillboard), "{answer:?}");
        assert!(setup.is_in(wait, until), "{answer:?}");
        assert!(feed.danger);

        setup.zkillboard.recover();
        setup.at += wait;
        let feed = setup.read_until("reading again", reading).await;
        assert_eq!(feed.state, KillFeedState::Reading { latest_at });
        assert!(!feed.danger);
        setup.shell.shutdown().await;
    }
}
