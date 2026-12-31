//! The `destinations` topic (spec #614, sections 3 to 5): which systems it
//! lists, where routes start, and when it is pushed. What a route may use and
//! which one is best is tested in `core`. Whole shells against a fake EVE,
//! on an in-memory network. The scenario numbers are the spec's.

mod ageing;
mod gated;
mod homes;
mod map_wide;
mod picked;
mod private;
mod pushes;
mod settings;
mod start;

use std::cell::Cell;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use crate::common::kill_world::released;
use crate::common::{Recorder, eventually, invite, sso_login};
use polarized_app::topic::{
    ActiveMapView, Destination, Destinations, MassState, Notice, RouteCounts, RoutePreference,
    RouteStart, UiMapId, UndoAction,
};
use polarized_app::{Network, OpenOptions, Shell, TorStatus};
use polarized_esi::fake::{FakeCharacter, FakeSso, MemoryKeychain};
use polarized_runtime::{MemoryNetwork, Transport};
use tokio::sync::watch;
use tokio::time::Instant;

const JITA: u32 = 30_000_142;
/// Next to Jita, as are Maurasi and New Caldari. All four are in high-sec.
const PERIMETER: u32 = 30_000_144;
const MAURASI: u32 = 30_000_140;
/// A C2 and a C1, which no stargate leads to.
const J123555: u32 = 31_000_709;
const J105443: u32 = 31_000_007;
/// Three more in J-space.
const J111613: u32 = 31_002_318;
const J150625: u32 = 31_001_827;
const J214534: u32 = 31_000_100;
const NEW_CALDARI: u32 = 30_000_145;
/// 11 jumps from Jita by gate.
const AMARR: u32 = 30_002_187;

/// Next to Tama, in high-sec.
const NOURVUKAIKEN: u32 = 30_001_376;
/// Low-sec.
const TAMA: u32 = 30_002_813;
/// 1DQ1-A, in null-sec.
const DELVE_STAGING: u32 = 30_004_759;
/// A system that static data doesn't have.
const UNKNOWN: u32 = 39_999_999;

const ARR: u64 = 2_112_625_428;

/// Installations on one in-memory network, which share one fake EVE, and a
/// time of the test's own for polling it.
struct World {
    network: MemoryNetwork,
    sso: FakeSso,
    now: Cell<SystemTime>,
    dir: tempfile::TempDir,
}

impl World {
    async fn new() -> Self {
        Self {
            network: MemoryNetwork::new(),
            sso: FakeSso::start().await,
            now: Cell::new(SystemTime::now()),
            dir: tempfile::tempdir().unwrap(),
        }
    }

    fn dir(&self, name: &str) -> PathBuf {
        self.dir.path().join(name)
    }

    /// Installation `name`, opened again if it has been shut down, which
    /// combines pushes over `window`.
    async fn open_with_window(&self, name: &str, window: Duration) -> Shell<Recorder> {
        self.open_on(name, self.network.transport(), window).await
    }

    /// Installation `name` as [`open`](Self::open) gives it, on this
    /// `transport` of the network's.
    async fn open_through(&self, name: &str, transport: impl Transport) -> Shell<Recorder> {
        self.open_on(name, transport, Duration::from_millis(1))
            .await
    }

    async fn open_on(
        &self,
        name: &str,
        transport: impl Transport,
        window: Duration,
    ) -> Shell<Recorder> {
        let (_, tor) = watch::channel(TorStatus::Ready);
        let options = OpenOptions {
            network: Network {
                transport: Arc::new(transport),
                tor,
            },
            combine_window: window,
            ..OpenOptions::default()
        };
        released(&self.dir(name)).await;
        let login = sso_login(&self.sso, Arc::new(MemoryKeychain::default()));
        Shell::open_with(self.dir(name), Recorder::default(), login, options)
            .await
            .unwrap()
    }

    async fn open(&self, name: &str) -> Shell<Recorder> {
        self.open_with_window(name, Duration::from_millis(1)).await
    }

    /// Logs character `id` in to `shell`, online in space in `system`.
    async fn log_in(&self, shell: &Shell<Recorder>, id: u64, name: &str, system: u32) {
        self.sso.set_character(id, FakeCharacter::in_space(system));
        self.sso.will_log_in(id, name);
        shell.login_character().await.unwrap();
        self.poll(shell, 5).await;
    }

    /// Character `id` jumps to `system`, which `shell` sees.
    async fn jump(&self, shell: &Shell<Recorder>, id: u64, system: u32) {
        // A jump is only told from two sightings close together.
        self.poll(shell, 5).await;
        self.sso
            .update_character(id, |c| c.solar_system_id = system);
        self.poll(shell, 5).await;
    }

    /// `shell` polls the fake EVE, `secs` after the last poll of any.
    async fn poll(&self, shell: &Shell<Recorder>, secs: u64) {
        self.now.set(self.now.get() + Duration::from_secs(secs));
        shell.poll_characters_at(self.now.get()).await;
    }
}

/// `shell` creates a map named `name` with `homes`, its active one, which the
/// topic shows once this returns.
async fn map(shell: &Shell<Recorder>, name: &str, homes: &[u32]) -> UiMapId {
    let map = shell.create_map(name.into()).await.unwrap();
    for &home in homes {
        shell.add_home(map.clone(), home).await.unwrap();
    }
    pushed(shell, "the homes", |d| {
        let listed = d.list.iter().filter(|line| line.home).count();
        d.map_id.as_ref() == Some(&map) && listed == homes.len()
    })
    .await;
    map
}

/// Waits until the last push of the topic is one that `check` holds for, and
/// gives it.
async fn pushed(
    shell: &Shell<Recorder>,
    what: &str,
    check: impl Fn(&Destinations) -> bool,
) -> Destinations {
    eventually(what, || async {
        shell.sink().last::<Destinations>().filter(|d| check(d))
    })
    .await
}

/// Over which [`idle_for_a_window`] has pushes combined, and a time that is
/// short beside it.
const WINDOW: Duration = Duration::from_secs(10);
const MOMENT: Duration = Duration::from_millis(1);

/// `shell`, which is installation "a" with Jita on its only map `map`, opened
/// again with [`WINDOW`]. Jita is the start, and it is longer than the window
/// since the routes from there were searched. Time is simulated from here on.
async fn idle_for_a_window(world: &World, shell: Shell<Recorder>, map: UiMapId) -> Shell<Recorder> {
    shell.shutdown().await;
    drop(shell);
    let shell = world.open_with_window("a", WINDOW).await;
    tokio::time::pause();
    shell.select_system(map, Some(JITA)).await.unwrap();
    pushed(&shell, "the start", |d| d.start.is_some()).await;
    tokio::time::sleep(2 * WINDOW).await;
    shell
}

/// The undo toasts so far, each by its token and what it undoes.
fn undoables(shell: &Shell<Recorder>) -> Vec<(u32, UndoAction)> {
    let notices = shell.sink().all::<Notice>().into_iter();
    notices
        .filter_map(|notice| match notice {
            Notice::Undoable { token, action, .. } => Some((token, action)),
            _ => None,
        })
        .collect()
}

/// The token of the only undo toast so far, which has to undo `expected`.
fn only_undoable(shell: &Shell<Recorder>, expected: &UndoAction) -> u32 {
    let toasts = undoables(shell);
    let [(token, action)] = toasts.as_slice() else {
        panic!("expected one undo toast, got {toasts:?}");
    };
    assert_eq!(action, expected);
    *token
}

/// Has `add` put New Caldari on the list of a new map of `shell`'s and
/// `remove` take it off, and fails the test if either pushes the map's view.
/// Gives the list with it on.
async fn pushes_only_the_list(
    shell: &Shell<Recorder>,
    add: impl AsyncFnOnce(UiMapId),
    remove: impl AsyncFnOnce(UiMapId),
) -> Destinations {
    let map = map(shell, "Chain", &[JITA]).await;
    shell.select_system(map.clone(), Some(JITA)).await.unwrap();
    pushed(shell, "the start", |d| d.start.is_some()).await;
    eventually("the selection in the view", || async {
        let view = shell.sink().last::<ActiveMapView>()?.map?;
        view.selected
    })
    .await;
    shell.sink().clear();

    add(map.clone()).await;
    let expected = [("Jita", Some(0), None), ("New Caldari", Some(1), None)];
    let shown = pushed(shell, "the route to it", |d| lines(d) == expected).await;
    assert!(!shown.list[1].showing);
    remove(map.clone()).await;
    pushed(shell, "the line gone", |d| d.list.len() == 1).await;

    // The view after them is the next edit's.
    let label = Some("Trade".to_owned());
    (shell.set_label(map, JITA, label.clone())).await.unwrap();
    eventually("the label in the view", || async {
        let view = shell.sink().last::<ActiveMapView>()?.map?;
        (view.systems[0].label == label).then_some(())
    })
    .await;
    assert_eq!(shell.sink().all::<ActiveMapView>().len(), 1);
    shown
}

/// The ID of the connection between `a` and `b` that has no founding
/// signature.
fn connection(a: u32, b: u32) -> String {
    format!("{}:{}", a.min(b), a.max(b))
}

/// Each line's name, and the jumps of its main and its doubtful route.
fn lines(destinations: &Destinations) -> Vec<(&str, Option<u32>, Option<u32>)> {
    let jumps = |route: Option<RouteCounts>| route.map(|route| route.jumps);
    let list = destinations.list.iter();
    list.map(|d| (d.system_name.as_str(), jumps(d.main), jumps(d.doubtful)))
        .collect()
}
