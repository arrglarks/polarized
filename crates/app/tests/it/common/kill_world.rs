//! Whole installations that share kills, on an in-memory network and with
//! one fake zKillboard, in a time of the test's own.

use std::cell::Cell;
use std::collections::BTreeMap;
use std::fs::{File, TryLockError};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

use polarized_app::topic::{KillFeedState, Kills, PeerLine, UiMapId, UtcMillis};
use polarized_app::{Login, Network, OpenOptions, Shell, TorStatus};
use polarized_runtime::MemoryNetwork;
use polarized_zkillboard::ZkillboardConfig;
use polarized_zkillboard::fake::{FakeKill, FakeZkillboard};
use tokio::sync::watch;

use super::{Recorder, eventually, offline_login};

/// J150625, a C4: the home of every map here.
pub const J150625: u32 = 31_001_827;

pub const SECOND: Duration = Duration::from_secs(1);
pub const MINUTE: Duration = Duration::from_secs(60);

/// How long to wait for what a disk holds up: a single write can take
/// seconds on a busy one. This only bounds a failure.
const DISK_PATIENCE: Duration = Duration::from_secs(60);

/// The in-memory network, one fake zKillboard, every installation's data
/// directory, and the time.
pub struct KillWorld {
    pub network: MemoryNetwork,
    pub zkillboard: FakeZkillboard,
    pub dir: tempfile::TempDir,
    /// The time it started at: now, in whole seconds as zKillboard gives
    /// times.
    pub started: SystemTime,
    /// The time the next read is made at.
    now: Cell<SystemTime>,
}

impl KillWorld {
    pub async fn new() -> Self {
        let since_epoch = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH);
        let started = SystemTime::UNIX_EPOCH + Duration::from_secs(since_epoch.unwrap().as_secs());
        Self {
            network: MemoryNetwork::new(),
            zkillboard: FakeZkillboard::start().await,
            dir: tempfile::tempdir().unwrap(),
            started,
            now: Cell::new(started),
        }
    }

    pub fn dir(&self, name: &str) -> PathBuf {
        self.dir.path().join(name)
    }

    pub fn now(&self) -> SystemTime {
        self.now.get()
    }

    /// Lets `time` pass in which no installation does anything, as when the
    /// computer sleeps.
    pub fn pass(&self, time: Duration) {
        self.now.set(self.now() + time);
    }

    /// An installation that reads the fake zKillboard when it is stepped,
    /// and waits 2 minutes and `spread` for others to.
    pub async fn reader(&self, name: &str, spread: Duration) -> Shell<Recorder> {
        self.open(name, Some(self.zkillboard.config()), spread)
            .await
    }

    /// An installation that never reads.
    pub async fn other(&self, name: &str) -> Shell<Recorder> {
        self.open(name, None, Duration::ZERO).await
    }

    pub async fn open(
        &self,
        name: &str,
        zkillboard: Option<ZkillboardConfig>,
        spread: Duration,
    ) -> Shell<Recorder> {
        self.open_with(name, zkillboard, spread, offline_login())
            .await
    }

    /// [`open`](Self::open) with a login, for gated maps.
    pub async fn open_with(
        &self,
        name: &str,
        zkillboard: Option<ZkillboardConfig>,
        spread: Duration,
        login: Login,
    ) -> Shell<Recorder> {
        let options = OpenOptions {
            zkillboard,
            kill_spread: Some(spread),
            ..self.options()
        };
        self.open_options(name, login, options).await
    }

    /// The options of an installation on the network that reads the fake
    /// zKillboard, for tests that change some.
    pub fn options(&self) -> OpenOptions {
        let (_, tor) = watch::channel(TorStatus::Ready);
        OpenOptions {
            network: Network {
                transport: Arc::new(self.network.transport()),
                tor,
            },
            zkillboard: Some(self.zkillboard.config()),
            kill_spread: Some(Duration::ZERO),
            combine_window: Duration::from_millis(1),
            ..OpenOptions::default()
        }
    }

    pub async fn open_options(
        &self,
        name: &str,
        login: Login,
        options: OpenOptions,
    ) -> Shell<Recorder> {
        released(&self.dir(name)).await;
        Shell::open_with(&self.dir(name), Recorder::default(), login, options)
            .await
            .unwrap()
    }

    /// Kill `id` in `system` this long ago, uploaded now, to be published.
    pub fn kill(&self, id: u64, system: u32, ago: Duration) -> FakeKill {
        let mut kill = FakeKill::new(id, system, self.now());
        kill.killed_at = self.now() - ago;
        kill
    }

    /// Publishes kill `id` in J150625, uploaded now. It happened a minute
    /// before the test started. Gives its number.
    pub fn publish(&self, id: u64) -> u64 {
        let mut kill = FakeKill::new(id, J150625, self.now());
        kill.killed_at = self.started - MINUTE;
        self.zkillboard.publish(kill)
    }

    /// `shell` reads, a second at a time, until the file after `newest`
    /// turned out not to be there yet.
    pub async fn read_past(&self, shell: &Shell<Recorder>, newest: u64) {
        for _ in 0..120 {
            if self.step(shell).await == Some(Some(newest + 1)) {
                return;
            }
            self.pass(SECOND);
        }
        panic!("gave up reading: {:?}", self.zkillboard.requests());
    }

    /// When each of [`publish`](Self::publish)'s kills happened.
    pub fn killed_at(&self) -> UtcMillis {
        (self.started - MINUTE).into()
    }

    /// `shell` makes a request now if one is due. Gives the number asked
    /// for: `Some(None)` is the pointer.
    pub async fn step(&self, shell: &Shell<Recorder>) -> Option<Option<u64>> {
        let before = self.zkillboard.requests().len();
        shell.read_kills_at(self.now()).await;
        let requests = self.zkillboard.requests();
        assert!(requests.len() <= before + 1, "one request at most");
        requests.get(before).map(|request| request.number())
    }

    /// Lets `time` pass, in which each of `shells` reads once a second, and
    /// what they send each other arrives within that second. Gives the
    /// numbers each asked for, as [`step`](Self::step) does.
    pub async fn run<const N: usize>(
        &self,
        time: Duration,
        shells: [&Shell<Recorder>; N],
    ) -> [Vec<Option<u64>>; N] {
        let mut asked = [const { Vec::new() }; N];
        self.settle().await;
        for _ in 0..time.as_secs() {
            for (shell, asked) in shells.iter().zip(&mut asked) {
                asked.extend(self.step(shell).await);
            }
            self.pass(SECOND);
            self.settle().await;
        }
        asked
    }

    /// Waits until the installations have dealt with all they sent each
    /// other. That can take seconds: one reads nothing more from a peer
    /// while it writes the changes that peer sent to disk (#513).
    ///
    /// Only for tests on one thread, where [`let_all_run`] does as it says.
    /// Past a burst, kill messages wait up to 2 seconds before they are sent,
    /// and this doesn't wait for those.
    pub async fn settle(&self) {
        let deadline = Instant::now() + DISK_PATIENCE;
        loop {
            // What an installation got from one member it passes on to the
            // next, so it is over once nobody has sent anything for a while.
            let sent = self.network.bytes_sent();
            let_all_run().await;
            // A session sends kills when a timer goes off, at once but for
            // the timer's precision of 1 ms. This one was set after it, for
            // later, so it goes off after it however slow the machine is.
            tokio::time::sleep(Duration::from_millis(2)).await;
            let_all_run().await;
            if self.network.is_quiet() && self.network.bytes_sent() == sent {
                return;
            }
            assert!(Instant::now() < deadline, "they still send each other more");
        }
    }
}

/// Lets every task that is ready run, and those they wake.
async fn let_all_run() {
    // Each turn lets all those run that are ready by then, on a runtime with
    // one thread.
    for _ in 0..20 {
        tokio::task::yield_now().await;
    }
}

/// Waits until no installation has `dir` open. `shutdown()` gives up on a
/// slow disk after 5 seconds, as the app then quits, which ends whatever is
/// still being written. Here that goes on, and keeps the directory locked.
pub async fn released(dir: &Path) {
    let deadline = Instant::now() + DISK_PATIENCE;
    loop {
        match File::open(dir.join("LOCK")).map(|lock| lock.try_lock()) {
            Err(e) if e.kind() == ErrorKind::NotFound => return,
            Ok(Ok(())) => return,
            Ok(Err(TryLockError::WouldBlock)) => {}
            other => panic!("{other:?}"),
        }
        assert!(Instant::now() < deadline, "{dir:?} is still open");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// `shell` creates a map with home J150625.
pub async fn create(shell: &Shell<Recorder>, name: &str) -> UiMapId {
    let map = shell.create_map(name.into()).await.unwrap();
    shell.add_home(map.clone(), J150625).await.unwrap();
    map
}

/// `shell` joins by `invite`, which makes the map its active one, and has
/// `peers` connected and the map's home when this returns.
pub async fn join(shell: &Shell<Recorder>, invite: String, map: &UiMapId, peers: usize) {
    shell.join_map(invite).await.unwrap();
    shell.set_active_map(map.clone()).await.unwrap();
    connected(shell, peers).await;
    eventually("the map to arrive", || async {
        let view = shell.get_active_map_view().await.ok()?.map?;
        (view.systems.len() == 1).then_some(())
    })
    .await;
}

/// Waits until `shell`'s active map has `count` peers connected.
pub async fn connected(shell: &Shell<Recorder>, count: usize) {
    eventually(&format!("{count} peers"), || async {
        let peers = shell.get_active_map_peers().peers;
        let connected = peers.iter().filter(|p| p.state == PeerLine::Connected);
        (connected.count() == count).then_some(())
    })
    .await;
}

/// Waits until `shell` was pushed `count` kills in J150625, and no others,
/// the latest at `latest_at`.
pub async fn shows(shell: &Shell<Recorder>, count: u32, latest_at: UtcMillis) {
    eventually(&format!("{count} kills"), || async {
        let pushed = shell.sink().last::<Kills>()?;
        let [system] = pushed.systems.as_slice() else {
            return None;
        };
        let shown = (system.system_id, system.count, system.latest_at);
        (shown == (J150625, count, latest_at)).then_some(())
    })
    .await;
}

/// Where the active map's kills come from, once that was pushed.
pub async fn feed(shell: &Shell<Recorder>) -> KillFeedState {
    let feed = shell.get_kills().feed;
    eventually(&format!("a push of {feed:?}"), || async {
        (shell.sink().last::<Kills>()?.feed == feed).then_some(())
    })
    .await;
    feed.state
}

/// Every file under `dir` but the lock, with what it holds. Windows lets
/// nobody read the lock file while an installation has it locked.
pub fn files(dir: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut found = BTreeMap::new();
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            found.append(&mut files(&path));
        } else if path.file_name().is_none_or(|name| name != "LOCK") {
            found.insert(path.clone(), std::fs::read(path).unwrap());
        }
    }
    found
}
