//! Members of a map pass kills on to each other (spec #382 §4, ADR 0019).
//! Whole installations on an in-memory network instead of Tor, of which
//! only some read a fake zKillboard. Hostile peers are tested in
//! `polarized-runtime`.

mod common;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use common::{Recorder, eventually, invite, offline_login};
use polarized_app::topic::{Kills, UiMapId, UtcMillis};
use polarized_app::{Network, OpenOptions, Shell, TorStatus};
use polarized_runtime::MemoryNetwork;
use polarized_zkillboard::fake::{FIRST_NUMBER, FakeKill, FakeZkillboard};
use tokio::sync::watch;

/// J150625, a C4: the home of every map here.
const J150625: u32 = 31_001_827;

const MINUTE: Duration = Duration::from_secs(60);

/// The time now, in whole seconds as zKillboard gives times.
fn now() -> SystemTime {
    let secs = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    SystemTime::UNIX_EPOCH + Duration::from_secs(secs)
}

/// The in-memory network, one fake zKillboard, and every installation's
/// data directory.
struct World {
    network: MemoryNetwork,
    zkillboard: FakeZkillboard,
    dir: tempfile::TempDir,
    started: SystemTime,
}

impl World {
    async fn new() -> Self {
        Self {
            network: MemoryNetwork::new(),
            zkillboard: FakeZkillboard::start().await,
            dir: tempfile::tempdir().unwrap(),
            started: now(),
        }
    }

    fn dir(&self, name: &str) -> PathBuf {
        self.dir.path().join(name)
    }

    /// An installation that reads the fake zKillboard, when told to.
    async fn reader(&self, name: &str) -> Shell<Recorder> {
        self.open(name, true).await
    }

    /// An installation that never reads.
    async fn other(&self, name: &str) -> Shell<Recorder> {
        self.open(name, false).await
    }

    async fn open(&self, name: &str, reads: bool) -> Shell<Recorder> {
        let (_, tor) = watch::channel(TorStatus::Ready);
        let options = OpenOptions {
            network: Network {
                transport: Arc::new(self.network.transport()),
                tor,
            },
            zkillboard: reads.then(|| self.zkillboard.config()),
            ..OpenOptions::default()
        };
        let login = offline_login();
        Shell::open_with(&self.dir(name), Recorder::default(), login, options)
            .await
            .unwrap()
    }

    /// Publishes kill `id` in J150625, a minute old.
    fn publish(&self, id: u64) -> UtcMillis {
        let mut kill = FakeKill::new(id, J150625, self.started);
        kill.killed_at = self.started - MINUTE;
        self.zkillboard.publish(kill.clone());
        UtcMillis::from(kill.killed_at)
    }

    /// `shell` reads from `at` on, a second at a time, until the file after
    /// `newest` turned out not to be there yet. Returns when it was.
    async fn read_past(
        &self,
        shell: &Shell<Recorder>,
        newest: u64,
        mut at: SystemTime,
    ) -> SystemTime {
        let asked = self.zkillboard.requests().len();
        for _ in 0..120 {
            shell.read_kills_at(at).await;
            at += Duration::from_secs(1);
            let requests = self.zkillboard.requests();
            if requests[asked..]
                .iter()
                .any(|r| r.number() == Some(newest + 1))
            {
                return at;
            }
        }
        panic!("gave up reading: {:?}", self.zkillboard.requests());
    }
}

/// `shell` creates a map with home J150625.
async fn create(shell: &Shell<Recorder>, name: &str) -> UiMapId {
    let map = shell.create_map(name.into()).await.unwrap();
    shell.add_home(map.clone(), J150625).await.unwrap();
    map
}

/// `shell` joins by `invite`, which makes the map its active one.
async fn join(shell: &Shell<Recorder>, invite: String, map: &UiMapId) {
    shell.join_map(invite).await.unwrap();
    shell.set_active_map(map.clone()).await.unwrap();
}

/// Waits until `shell` was pushed `count` kills in J150625, the latest at
/// `latest_at`.
async fn shows(shell: &Shell<Recorder>, count: u32, latest_at: UtcMillis) {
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

/// Every file under `dir`, with what it holds.
fn files(dir: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut found = BTreeMap::new();
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            found.append(&mut files(&path));
        } else {
            found.insert(path.clone(), std::fs::read(path).unwrap());
        }
    }
    found
}

#[tokio::test]
async fn members_connected_through_another_and_late_ones_get_the_kills_too() {
    let world = World::new().await;
    // Only A reads. B knows A, and C knows only B, as A is offline when C
    // joins and B's invite is the one it has.
    let a = world.reader("a").await;
    let map = create(&a, "Chain").await;
    let b = world.other("b").await;
    join(&b, invite(&a, &map).await, &map).await;

    world.publish(1);
    let killed_at = world.publish(2);
    let at = world.read_past(&a, FIRST_NUMBER + 2, world.started).await;
    shows(&a, 2, killed_at).await;
    shows(&b, 2, killed_at).await;

    // A quits, and C joins late, from B alone.
    a.shutdown().await;
    let c = world.other("c").await;
    join(&c, invite(&b, &map).await, &map).await;
    shows(&c, 2, killed_at).await;

    // A reader comes back and reads another. It reaches all.
    let a = world.reader("a").await;
    world.publish(3);
    world.read_past(&a, FIRST_NUMBER + 3, at).await;
    for shell in [&a, &b, &c] {
        shows(shell, 3, killed_at).await;
    }
    for shell in [a, b, c] {
        shell.shutdown().await;
    }
}

#[tokio::test]
async fn kills_heard_in_one_map_stay_out_of_the_installations_other_maps() {
    let world = World::new().await;
    let a = world.reader("a").await;
    let shared = create(&a, "Shared").await;
    let b = world.other("b").await;
    let others = create(&b, "Others").await;
    let c = world.other("c").await;
    join(&c, invite(&b, &others).await, &others).await;
    join(&b, invite(&a, &shared).await, &shared).await;

    let killed_at = world.publish(1);
    world.read_past(&a, FIRST_NUMBER + 1, world.started).await;
    shows(&b, 1, killed_at).await;
    // The map B creates now is the active one.
    let later = create(&b, "Later").await;
    tokio::time::sleep(Duration::from_millis(500)).await;

    assert_eq!(b.get_kills().map_id, Some(later));
    assert_eq!(b.get_kills().systems, []);
    b.set_active_map(others.clone()).await.unwrap();
    assert_eq!(b.get_kills().systems, []);
    assert_eq!(c.get_kills().map_id, Some(others));
    assert_eq!(c.get_kills().systems, []);
    for shell in [a, b, c] {
        shell.shutdown().await;
    }
}

#[tokio::test]
async fn kills_heard_from_a_member_change_nothing_on_disk() {
    let world = World::new().await;
    let a = world.reader("a").await;
    let map = create(&a, "Chain").await;
    let b = world.other("b").await;
    join(&b, invite(&a, &map).await, &map).await;
    eventually("B to hold the map", || async {
        let view = b.get_active_map_view().await.ok()?.map?;
        (view.systems.len() == 1).then_some(())
    })
    .await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    let before = files(&world.dir("b"));

    let killed_at = world.publish(1);
    world.read_past(&a, FIRST_NUMBER + 1, world.started).await;
    shows(&b, 1, killed_at).await;
    tokio::time::sleep(Duration::from_millis(500)).await;

    assert_eq!(files(&world.dir("b")), before);
    a.shutdown().await;
    b.shutdown().await;
}
