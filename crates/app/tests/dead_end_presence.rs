//! A dead end with an online character in it leaves its hub's group (#400):
//! the map view is pushed again when presence moves a character, ours or a
//! peer's, into or out of a dead end. Installations share an in-memory
//! network instead of Tor, against a fake EVE SSO, ESI and EVE-Scout.

mod common;

use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use common::{Recorder, eventually, invite, offline_login, sso_login};
use polarized_app::topic::{ActiveMapView, MapView};
use polarized_app::{Login, Network, OpenOptions, Shell, TorStatus};
use polarized_esi::fake::{FakeCharacter, FakeSso, MemoryKeychain};
use polarized_eve_scout::fake::{FakeEntry, FakeEveScout};
use polarized_runtime::MemoryNetwork;
use tokio::sync::watch;

const ARR: u64 = 2112625428;
const J123555: u32 = 31000709;
const THERA: u32 = 31000005;
/// Jita, Thera's dead end: on the map only through its import.
const JITA: u32 = 30000142;

async fn open(
    dir: &Path,
    network: &MemoryNetwork,
    login: Login,
    eve_scout: Option<&FakeEveScout>,
) -> Shell<Recorder> {
    let (_tor, status) = watch::channel(TorStatus::Ready);
    let network = Network {
        transport: Arc::new(network.transport()),
        tor: status,
    };
    let mut options = OpenOptions {
        network,
        ..OpenOptions::default()
    };
    if let Some(eve_scout) = eve_scout {
        options.eve_scout = eve_scout.config();
    }
    Shell::open_with(dir, Recorder::default(), login, options)
        .await
        .unwrap()
}

/// Whether `view` folds Jita into Thera's group.
fn jita_folded(view: &MapView) -> bool {
    view.dead_ends
        .iter()
        .any(|g| g.hub == THERA && g.systems.contains(&JITA))
}

/// A (with the fake EVE) makes a map with home J123555, imports Thera's
/// holes into J123555 and Jita, and B joins it.
struct Pair {
    sso: FakeSso,
    a: Shell<Recorder>,
    b: Shell<Recorder>,
    /// The time A's next poll pretends it is: each one 5 s on.
    clock: Mutex<SystemTime>,
    _eve_scout: FakeEveScout,
    _dir: tempfile::TempDir,
}

impl Pair {
    async fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let network = MemoryNetwork::new();
        let sso = FakeSso::start().await;
        let eve_scout = FakeEveScout::start().await;
        let login = sso_login(&sso, Arc::new(MemoryKeychain::default()));
        let a = open(&dir.path().join("a"), &network, login, Some(&eve_scout)).await;
        let map = a.create_map("Chain".into()).await.unwrap();
        a.add_home(map.clone(), J123555).await.unwrap();
        let now = SystemTime::now();
        eve_scout.list(
            &[
                FakeEntry::new(1, J123555, now),
                FakeEntry::new(2, JITA, now),
            ],
            now,
        );
        a.poll_eve_scout_at(now).await;
        let invite = invite(&a, &map).await;

        let b = open(&dir.path().join("b"), &network, offline_login(), None).await;
        b.join_map(invite).await.unwrap();
        let pair = Self {
            sso,
            a,
            b,
            clock: Mutex::new(now),
            _eve_scout: eve_scout,
            _dir: dir,
        };
        pair.pushed_to_b("Jita folded into Thera's group in B", jita_folded)
            .await;
        pair
    }

    /// A polls the fake ESI, 5 s after its last poll.
    async fn poll_a(&self) {
        let at = {
            let mut clock = self.clock.lock().unwrap();
            *clock += Duration::from_secs(5);
            *clock
        };
        self.a.poll_characters_at(at).await;
    }

    /// Waits for a view pushed to `shell` for which `check` holds.
    async fn pushed(&self, shell: &Shell<Recorder>, what: &str, check: impl Fn(&MapView) -> bool) {
        eventually(what, || async {
            let view = shell.sink().last::<ActiveMapView>()?.map?;
            check(&view).then_some(())
        })
        .await
    }

    async fn pushed_to_b(&self, what: &str, check: impl Fn(&MapView) -> bool) {
        self.pushed(&self.b, what, check).await
    }
}

#[tokio::test]
async fn a_peers_character_in_a_dead_end_unfolds_it_until_it_logs_off() {
    let pair = Pair::new().await;

    // In Jita from the start: no jump, so Jita stays a dead end.
    pair.sso.set_character(ARR, FakeCharacter::in_space(JITA));
    pair.sso.will_log_in(ARR, "Arr Glarks");
    pair.a.login_character().await.unwrap();
    pair.poll_a().await;
    pair.pushed(&pair.a, "Jita out of the group in A", |v| {
        !jita_folded(v) && v.systems.iter().any(|s| s.id == JITA)
    })
    .await;
    pair.pushed_to_b("Jita out of the group in B", |v| {
        !jita_folded(v) && v.dead_ends.iter().all(|g| g.hs == 0)
    })
    .await;

    // Logged off in the game: ESI's online state is asked for less often
    // than the location.
    pair.sso.update_character(ARR, |p| p.online = false);
    *pair.clock.lock().unwrap() += Duration::from_secs(120);
    pair.poll_a().await;
    pair.pushed_to_b("Jita back in the group in B", |v| {
        jita_folded(v) && v.dead_ends.iter().any(|g| g.hs == 1)
    })
    .await;
    pair.pushed(&pair.a, "Jita back in the group in A", jita_folded)
        .await;
    pair.a.shutdown().await;
    pair.b.shutdown().await;
}

#[tokio::test]
async fn a_stale_character_still_keeps_its_dead_end_out_of_the_group() {
    let pair = Pair::new().await;
    pair.sso.set_character(ARR, FakeCharacter::in_space(JITA));
    pair.sso.will_log_in(ARR, "Arr Glarks");
    pair.a.login_character().await.unwrap();
    pair.poll_a().await;
    pair.pushed(&pair.a, "Jita out of the group in A", |v| !jita_folded(v))
        .await;

    pair.sso.fail_next(ARR, 503, None);
    pair.poll_a().await;
    let ours = pair.a.get_presence().characters;
    assert!(ours[0].stale && ours[0].online, "ESI failed");
    let view = pair.a.get_active_map_view().await.unwrap().map.unwrap();
    assert!(!jita_folded(&view), "still shown where it last said");
    pair.a.shutdown().await;
    pair.b.shutdown().await;
}
