//! Members of a map share the load of fetching EVE-Scout's feed (ADR
//! 0015): an import notes when its copy was fetched in the map, and an
//! installation whose maps all note a recent fetch by another member
//! doesn't fetch, until that member stops. Two installations on an
//! in-memory network instead of Tor, against one fake EVE-Scout, so its
//! request count is the load on EVE-Scout.

use std::future::Future;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use polarized_app::topic::{EveScoutState, MapView, UiMapId, UtcMillis};
use polarized_app::{Clipboard, Login, Network, OpenOptions, Shell, Sink, TorStatus, UiEvent};
use polarized_esi::fake::{MemoryKeychain, NoBrowser};
use polarized_esi::{EsiConfig, SsoConfig};
use polarized_eve_scout::fake::{FakeEntry, FakeEveScout};
use polarized_eve_scout::{PEER_GRACE, POLL_INTERVAL};
use polarized_runtime::MemoryNetwork;
use tokio::sync::watch;

/// J150625, a C4.
const J150625: u32 = 31_001_827;

/// Keeps nothing: these tests read state through commands.
struct Quiet;

impl Sink for Quiet {
    fn emit<E: UiEvent>(&self, _: &E) {}
}

#[derive(Clone, Default)]
struct FakeClipboard(Arc<Mutex<Option<String>>>);

impl Clipboard for FakeClipboard {
    fn read_text(&mut self) -> Result<Option<String>, String> {
        Ok(self.0.lock().unwrap().clone())
    }

    fn write_text(&mut self, text: &str) -> Result<(), String> {
        *self.0.lock().unwrap() = Some(text.to_owned());
        Ok(())
    }
}

async fn open(dir: &Path, network: &MemoryNetwork, eve_scout: &FakeEveScout) -> Shell<Quiet> {
    let (_tor, status) = watch::channel(TorStatus::Ready);
    let login = Login {
        config: SsoConfig::eve("unused"),
        esi: EsiConfig::eve(),
        keychain: Arc::new(MemoryKeychain::default()),
        browser: Arc::new(NoBrowser),
    };
    let options = OpenOptions {
        network: Network {
            transport: Arc::new(network.transport()),
            tor: status,
        },
        eve_scout: eve_scout.config(),
        ..OpenOptions::default()
    };
    Shell::open_with(dir, Quiet, login, options).await.unwrap()
}

fn now() -> SystemTime {
    let secs = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    SystemTime::UNIX_EPOCH + Duration::from_secs(secs)
}

/// Polls `check` until it returns `Some`.
async fn eventually<T, F: Future<Output = Option<T>>>(
    what: &str,
    mut check: impl FnMut() -> F,
) -> T {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(20);
    loop {
        if let Some(value) = check().await {
            return value;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "gave up waiting for {what}"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// A creates a map with home J150625, and B joins it.
struct Pair {
    eve_scout: FakeEveScout,
    a: Shell<Quiet>,
    b: Shell<Quiet>,
    map: UiMapId,
    _dir: tempfile::TempDir,
}

impl Pair {
    async fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let network = MemoryNetwork::new();
        let eve_scout = FakeEveScout::start().await;
        let a = open(&dir.path().join("a"), &network, &eve_scout).await;
        let clipboard = FakeClipboard::default();
        a.watch_clipboard_every(clipboard.clone(), Duration::from_millis(10));
        let map = a.create_map("Chain".into()).await.unwrap();
        a.add_home(map.clone(), J150625).await.unwrap();
        a.copy_invite(map.clone()).await.unwrap();
        let invite = clipboard.0.lock().unwrap().clone().unwrap();
        let b = open(&dir.path().join("b"), &network, &eve_scout).await;
        b.join_map(invite).await.unwrap();
        b.set_active_map(map.clone()).await.unwrap();
        Self {
            eve_scout,
            a,
            b,
            map,
            _dir: dir,
        }
    }

    /// Lists `entries` entries from Thera into J150625, generated at `at`.
    fn list(&self, entries: u64, at: SystemTime) {
        let listed: Vec<_> = (1..=entries)
            .map(|id| FakeEntry::new(id, J150625, at))
            .collect();
        self.eve_scout.list(&listed, at);
    }

    /// Waits until B's map shows `count` imported connections.
    async fn b_sees(&self, count: usize) {
        eventually("B to see A's import", || async {
            let view: MapView = self.b.get_active_map_view().await.ok()?.map?;
            assert_eq!(view.map_id, self.map);
            let imported = view
                .connections
                .iter()
                .filter(|c| c.eve_scout_entry.is_some())
                .count();
            (imported == count).then_some(())
        })
        .await
    }

    fn requests(&self) -> usize {
        self.eve_scout.requests().len()
    }
}

#[tokio::test]
async fn a_member_whose_peer_just_fetched_doesnt_fetch_and_shows_the_peers_fetch() {
    let pair = Pair::new().await;
    let start = now();
    pair.list(1, start);

    pair.a.poll_eve_scout_at(start).await;
    assert_eq!(pair.requests(), 1);
    pair.b_sees(1).await;

    for second in (10..POLL_INTERVAL.as_secs()).step_by(10) {
        pair.b
            .poll_eve_scout_at(start + Duration::from_secs(second))
            .await;
    }

    assert_eq!(pair.requests(), 1);
    assert_eq!(
        pair.b.get_installation().eve_scout.state,
        EveScoutState::Fresh {
            fetched_at: UtcMillis::from(start)
        }
    );
    pair.a.shutdown().await;
    pair.b.shutdown().await;
}

#[tokio::test]
async fn the_member_that_fetched_last_keeps_fetching_and_another_takes_over_once_it_stops() {
    let pair = Pair::new().await;
    let start = now();
    pair.list(1, start);
    pair.a.poll_eve_scout_at(start).await;
    pair.b_sees(1).await;

    // A's next fetch is due first: B, a little later each time, never is.
    let next = start + POLL_INTERVAL;
    pair.list(2, next);
    pair.a.poll_eve_scout_at(next).await;
    pair.b_sees(2).await;
    pair.b
        .poll_eve_scout_at(next + Duration::from_secs(30))
        .await;
    assert_eq!(pair.requests(), 2);

    // A stops fetching: B takes over once A's last fetch is an interval
    // and the grace old.
    pair.b
        .poll_eve_scout_at(next + POLL_INTERVAL + PEER_GRACE - Duration::from_secs(1))
        .await;
    assert_eq!(pair.requests(), 2);
    pair.b
        .poll_eve_scout_at(next + POLL_INTERVAL + PEER_GRACE)
        .await;
    assert_eq!(pair.requests(), 3);
    pair.a.shutdown().await;
    pair.b.shutdown().await;
}

#[tokio::test]
async fn a_fetch_noted_in_the_future_holds_off_others_only_from_when_it_was_seen() {
    let pair = Pair::new().await;
    let start = now();
    pair.list(1, start);
    // A's clock runs an hour ahead.
    let ahead = start + Duration::from_secs(3600);
    pair.a.poll_eve_scout_at(ahead).await;
    pair.b_sees(1).await;

    pair.b.poll_eve_scout_at(start).await;
    assert_eq!(pair.requests(), 1);
    pair.b
        .poll_eve_scout_at(start + POLL_INTERVAL + PEER_GRACE)
        .await;
    assert_eq!(pair.requests(), 2);
    pair.a.shutdown().await;
    pair.b.shutdown().await;
}
