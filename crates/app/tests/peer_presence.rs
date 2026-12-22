//! Peers' characters on the map (#55): each installation shares its
//! switched-on characters with the map's peers, and the `presence` topic
//! merges them with our own. Installations share an in-memory network
//! instead of Tor.

use std::any::Any;
use std::future::Future;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use polarized_app::topic::{
    ActiveMapView, CharacterId, CharacterStatus, OfflineCharacter, PresenceEntry, PresenceShown,
    ShipShown, UiMapId,
};
use polarized_app::{Clipboard, Login, Network, OpenOptions, Shell, Sink, TorStatus, UiEvent};
use polarized_esi::fake::{FakeCharacter, FakeSso, MemoryKeychain, NoBrowser};
use polarized_esi::{EsiConfig, SsoConfig};
use polarized_runtime::{Installation, MapName, MemoryNetwork};
use tokio::sync::watch;

const ARR: u64 = 2112625428;
const BEE: u64 = 2112625429;
const J123555: u32 = 31000709;
const J105443: u32 = 31000007;
const JITA: u32 = 30000142;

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
    /// How many times `E` was pushed.
    fn count<E: UiEvent>(&self) -> usize {
        let pushes = self.0.lock().unwrap();
        pushes.iter().filter(|(name, _)| *name == E::NAME).count()
    }
}

/// A clipboard shared between the test and the shell's clipboard thread.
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

/// One installation on the test network.
async fn open(dir: &Path, network: &MemoryNetwork, login: Login) -> Shell<Recorder> {
    let (_tor, status) = watch::channel(TorStatus::Ready);
    let network = Network {
        transport: Arc::new(network.transport()),
        tor: status,
    };
    let options = OpenOptions {
        network,
        ..OpenOptions::default()
    };
    Shell::open_with(dir, Recorder::default(), login, options)
        .await
        .unwrap()
}

fn offline_login() -> Login {
    Login {
        config: SsoConfig::eve("unused"),
        esi: EsiConfig::eve(),
        keychain: Arc::new(MemoryKeychain::default()),
        browser: Arc::new(NoBrowser),
    }
}

fn sso_login(sso: &FakeSso) -> Login {
    Login {
        config: sso.config(),
        esi: sso.esi_config(),
        keychain: Arc::new(MemoryKeychain::default()),
        browser: Arc::new(sso.browser()),
    }
}

/// How long a test waits for something the in-memory network makes near
/// instant.
const PATIENCE: Duration = Duration::from_secs(20);

/// Polls `check` until it returns `Some`.
async fn eventually<T, F: Future<Output = Option<T>>>(
    what: &str,
    mut check: impl FnMut() -> F,
) -> T {
    let deadline = tokio::time::Instant::now() + PATIENCE;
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

/// A (with the fake EVE) creates a map with homes J123555 and J105443, and
/// B joins it.
struct Pair {
    sso: FakeSso,
    a: Shell<Recorder>,
    b: Shell<Recorder>,
    map: UiMapId,
    /// The time A's next poll pretends it is: each one 5 s on.
    clock: Mutex<SystemTime>,
    _dir: tempfile::TempDir,
}

impl Pair {
    async fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let network = MemoryNetwork::new();
        let sso = FakeSso::start().await;
        let a = open(&dir.path().join("a"), &network, sso_login(&sso)).await;
        let clipboard = FakeClipboard::default();
        a.watch_clipboard_every(clipboard.clone(), Duration::from_millis(10));
        let map = a.create_map("Chain".into()).await.unwrap();
        a.add_home(map.clone(), J123555).await.unwrap();
        a.add_home(map.clone(), J105443).await.unwrap();
        a.copy_invite(map.clone()).await.unwrap();
        let invite = clipboard.0.lock().unwrap().clone().unwrap();

        let b = open(&dir.path().join("b"), &network, offline_login()).await;
        b.join_map(invite).await.unwrap();
        Self {
            sso,
            a,
            b,
            map,
            clock: Mutex::new(SystemTime::now()),
            _dir: dir,
        }
    }

    /// Logs a character in to A, flying in space in `system`.
    async fn log_in(&self, id: u64, name: &str, system: u32) {
        self.sso.set_character(id, FakeCharacter::in_space(system));
        self.sso.will_log_in(id, name);
        self.a.login_character().await.unwrap();
        self.poll_a().await;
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

    /// B's `presence` topic entry for `id`, once `check` holds for it.
    async fn in_b(
        &self,
        id: u64,
        what: &str,
        check: impl Fn(&PresenceEntry) -> bool,
    ) -> PresenceEntry {
        eventually(what, || async {
            let presence = self.b.get_presence();
            assert_eq!(presence.map_id.as_ref(), Some(&self.map));
            presence
                .characters
                .into_iter()
                .find(|c| c.character_id == CharacterId(id))
                .filter(|c| check(c))
        })
        .await
    }

    /// `id` among the offline characters of B's `presence` topic, once
    /// `check` holds for it.
    async fn offline_in_b(
        &self,
        id: u64,
        what: &str,
        check: impl Fn(&OfflineCharacter) -> bool,
    ) -> OfflineCharacter {
        eventually(what, || async {
            self.b
                .get_presence()
                .offline
                .into_iter()
                .find(|c| c.character_id == CharacterId(id))
                .filter(|c| check(c))
        })
        .await
    }

    async fn gone_from_b(&self, id: u64, what: &str) {
        eventually(what, || async {
            (!self
                .b
                .get_presence()
                .characters
                .iter()
                .any(|c| c.character_id == CharacterId(id)))
            .then_some(())
        })
        .await
    }
}

#[tokio::test]
async fn a_character_switched_on_in_one_installation_is_present_in_its_peer_and_moves() {
    let pair = Pair::new().await;
    pair.log_in(ARR, "Arr Glarks", J123555).await;

    let seen = pair
        .in_b(ARR, "A's character in B", |c| c.system_id == Some(J123555))
        .await;
    assert_eq!(seen.name, "Arr Glarks");
    assert!(!seen.ours, "a peer's character");
    assert!(seen.online);
    assert_eq!(seen.system_name.as_deref(), Some("J123555"));
    assert_eq!(seen.ship_type_name.as_deref(), Some("Heron"));
    assert_eq!(seen.ship_name.as_deref(), Some("Scout"));
    assert!(!seen.stale);

    pair.sso
        .update_character(ARR, |p| p.solar_system_id = J105443);
    pair.poll_a().await;
    pair.in_b(ARR, "A's character to move in B", |c| {
        c.system_id == Some(J105443)
    })
    .await;
    assert!(pair.b.get_presence().characters.len() == 1, "listed once");
    pair.a.shutdown().await;
    pair.b.shutdown().await;
}

#[tokio::test]
async fn the_presence_topic_merges_our_characters_with_the_peers_by_name() {
    let pair = Pair::new().await;
    pair.log_in(ARR, "Arr Glarks", J123555).await;
    pair.in_b(ARR, "A's character in B", |_| true).await;

    // B now sees A's characters; A sees none of B's (B has none), but its
    // own are still there.
    let a_presence = pair.a.get_presence();
    assert_eq!(a_presence.characters.len(), 1);
    assert!(a_presence.characters[0].ours);

    pair.log_in(BEE, "Aardvark", J105443).await;
    eventually("both of A's characters in B, by name", || async {
        let names: Vec<_> = pair
            .b
            .get_presence()
            .characters
            .into_iter()
            .map(|c| c.name)
            .collect();
        (names == ["Aardvark", "Arr Glarks"]).then_some(())
    })
    .await;
    pair.a.shutdown().await;
    pair.b.shutdown().await;
}

#[tokio::test]
async fn a_character_switched_off_disappears_from_the_peer() {
    let pair = Pair::new().await;
    pair.log_in(ARR, "Arr Glarks", J123555).await;
    pair.in_b(ARR, "A's character in B", |_| true).await;

    pair.a
        .set_character_switch(CharacterId(ARR), pair.map.clone(), false)
        .await
        .unwrap();
    pair.gone_from_b(ARR, "the switched-off character to leave B")
        .await;
    pair.a.shutdown().await;
    pair.b.shutdown().await;
}

#[tokio::test]
async fn a_peer_that_quits_takes_its_characters_with_it_at_once() {
    let pair = Pair::new().await;
    pair.log_in(ARR, "Arr Glarks", J123555).await;
    pair.in_b(ARR, "A's character in B", |_| true).await;

    pair.a.shutdown().await;
    let quit = tokio::time::Instant::now();
    pair.gone_from_b(ARR, "A's character to leave B").await;
    assert!(quit.elapsed() < Duration::from_secs(2));
    pair.b.shutdown().await;
}

#[tokio::test]
async fn a_character_whose_login_expired_disappears_from_the_peer_until_it_logs_in_again() {
    let pair = Pair::new().await;
    // Short-lived access tokens: each poll refreshes, so a revoked login
    // shows at the next one.
    pair.sso.set_access_token_lifetime(30);
    pair.log_in(ARR, "Arr Glarks", J123555).await;
    pair.in_b(ARR, "A's character in B", |_| true).await;

    pair.sso.revoke(ARR);
    pair.poll_a().await;
    pair.gone_from_b(ARR, "the character whose login expired to leave B")
        .await;
    // A still lists it, as stale (#61).
    let ours = pair.a.get_presence().characters;
    assert_eq!(ours.len(), 1);
    assert_eq!(ours[0].character_id, CharacterId(ARR));
    assert!(ours[0].stale);

    // It moved while its login was expired. Logged in again, it isn't
    // shared until it is polled: where it was is out of date.
    pair.sso
        .update_character(ARR, |p| p.solar_system_id = J105443);
    pair.sso.will_log_in(ARR, "Arr Glarks");
    pair.a.login_character().await.unwrap();
    tokio::time::sleep(Duration::from_millis(1500)).await;
    assert!(
        !pair
            .b
            .get_presence()
            .characters
            .iter()
            .any(|c| c.character_id == CharacterId(ARR)),
        "shared before it was polled"
    );
    pair.poll_a().await;
    pair.in_b(ARR, "A's character back in B, where it is now", |c| {
        c.system_id == Some(J105443)
    })
    .await;
    pair.a.shutdown().await;
    pair.b.shutdown().await;
}

#[tokio::test]
async fn a_character_with_an_esi_error_is_still_shared_where_it_was_last_seen() {
    let pair = Pair::new().await;
    pair.log_in(ARR, "Arr Glarks", J123555).await;
    pair.in_b(ARR, "A's character in B", |_| true).await;

    pair.sso.fail_next(ARR, 503, None);
    pair.poll_a().await;
    assert!(pair.a.get_presence().characters[0].stale, "ESI failed");
    assert!(matches!(
        pair.a.get_characters().characters[0].status,
        CharacterStatus::EsiError { .. }
    ));

    // Once B sees a character A logged in after the error, it has A's
    // snapshot from after it too.
    pair.log_in(BEE, "Aardvark", J105443).await;
    pair.in_b(BEE, "A's second character in B", |_| true).await;
    let seen = pair.in_b(ARR, "A's character still in B", |_| true).await;
    assert_eq!(seen.system_id, Some(J123555));
    assert_eq!(seen.ship_name.as_deref(), Some("Scout"));
    pair.a.shutdown().await;
    pair.b.shutdown().await;
}

#[tokio::test]
async fn a_character_is_offline_while_it_is_on_the_roster_and_not_online() {
    let pair = Pair::new().await;
    pair.log_in(ARR, "Arr Glarks", J123555).await;
    pair.in_b(ARR, "A's character in B", |c| c.online).await;
    assert_eq!(pair.b.get_presence().offline, [], "online, so not offline");

    // Logged off in the game: A still shares it, as offline.
    pair.sso.update_character(ARR, |p| p.online = false);
    // ESI's online state is asked for less often than the location.
    *pair.clock.lock().unwrap() += Duration::from_secs(120);
    pair.poll_a().await;
    let off = pair
        .offline_in_b(ARR, "A's character offline in B", |c| c.joined_at.is_some())
        .await;
    assert_eq!(off.name, "Arr Glarks");
    assert!(off.last_seen_at.is_some(), "B saw it online");
    assert_eq!(pair.b.get_presence().offline.len(), 1, "listed once");

    // Switched off, it isn't shared any more, but it has been in the map.
    pair.a
        .set_character_switch(CharacterId(ARR), pair.map.clone(), false)
        .await
        .unwrap();
    pair.gone_from_b(ARR, "the switched-off character to leave B's presence")
        .await;
    assert_eq!(pair.b.get_presence().offline, [off]);
    pair.a.shutdown().await;
    pair.b.shutdown().await;
}

#[tokio::test]
async fn a_peers_character_stays_offline_after_the_peer_has_gone_and_after_a_restart() {
    let pair = Pair::new().await;
    pair.log_in(ARR, "Arr Glarks", J123555).await;
    pair.in_b(ARR, "A's character in B", |_| true).await;
    // A character that joins after it, and is listed by the roster alone:
    // once B has it, B has the first one's entry too.
    pair.log_in(BEE, "Aardvark", J105443).await;
    pair.a
        .set_character_switch(CharacterId(BEE), pair.map.clone(), false)
        .await
        .unwrap();
    let bee = pair
        .offline_in_b(BEE, "A's second character on the roster", |c| {
            c.joined_at.is_some()
        })
        .await;

    pair.a.shutdown().await;
    let gone = pair
        .offline_in_b(ARR, "A's character offline in B", |_| true)
        .await;
    assert!(gone.joined_at.is_some());
    assert!(gone.last_seen_at.is_some());
    pair.b.shutdown().await;

    // Only the roster outlives a restart: when B last saw it is forgotten.
    let network = MemoryNetwork::new();
    let b = open(&pair._dir.path().join("b"), &network, offline_login()).await;
    let presence = b.get_presence();
    assert_eq!(presence.characters, []);
    assert_eq!(
        presence.offline,
        [bee, gone].map(|c| OfflineCharacter {
            last_seen_at: None,
            ..c
        })
    );
    b.shutdown().await;
}

#[tokio::test]
async fn a_member_that_leaves_takes_its_characters_off_the_roster() {
    let pair = Pair::new().await;
    pair.log_in(ARR, "Arr Glarks", J123555).await;
    pair.in_b(ARR, "A's character in B", |_| true).await;
    pair.a
        .set_character_switch(CharacterId(ARR), pair.map.clone(), false)
        .await
        .unwrap();
    pair.offline_in_b(ARR, "A's character offline in B", |_| true)
        .await;

    pair.a.leave_map(pair.map.clone()).await.unwrap();
    eventually("A's character to go from B", || async {
        pair.b.get_presence().offline.is_empty().then_some(())
    })
    .await;
    pair.a.shutdown().await;
    pair.b.shutdown().await;
}

#[tokio::test]
async fn a_change_to_the_roster_alone_doesnt_push_the_map_view() {
    let pair = Pair::new().await;
    eventually("the map to arrive in B", || async {
        let view = pair.b.get_active_map_view().await.unwrap().map?;
        (view.systems.len() == 2).then_some(())
    })
    .await;
    // Pushes are combined for 100 ms: let the last ones out.
    tokio::time::sleep(Duration::from_millis(500)).await;
    let views = || pair.b.sink().count::<ActiveMapView>();
    let before = views();

    pair.log_in(ARR, "Arr Glarks", J123555).await;
    pair.a
        .set_character_switch(CharacterId(ARR), pair.map.clone(), false)
        .await
        .unwrap();
    pair.offline_in_b(ARR, "A's character on B's roster", |c| {
        c.joined_at.is_some()
    })
    .await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(views(), before, "the UI lays the map out on every push");

    pair.a.pin_system(pair.map.clone(), 30000142).await.unwrap();
    eventually("a change to the map itself to be pushed", || async {
        (views() > before).then_some(())
    })
    .await;
    pair.a.shutdown().await;
    pair.b.shutdown().await;
}

#[tokio::test]
async fn a_character_logged_in_already_switched_on_joins_the_roster_at_once() {
    // A logged-out character keeps its switches, perhaps from before the
    // map had a roster.
    let dir = tempfile::tempdir().unwrap();
    let network = MemoryNetwork::new();
    let installation = Installation::open(dir.path(), network.transport())
        .await
        .unwrap();
    let name = MapName::new("Chain".into()).unwrap();
    installation.create_map_for(name, &[ARR]).await.unwrap();
    installation.shutdown().await.unwrap();

    let sso = FakeSso::start().await;
    let shell = open(dir.path(), &network, sso_login(&sso)).await;
    sso.set_character(ARR, FakeCharacter::in_space(J123555));
    sso.will_log_in(ARR, "Arr Glarks");
    shell.login_character().await.unwrap();
    // Not polled yet, so nothing says it is online.
    eventually("the character to be on the roster", || async {
        let offline = shell.get_presence().offline;
        (offline.len() == 1 && offline[0].joined_at.is_some()).then_some(())
    })
    .await;
    shell.shutdown().await;
}

/// The connections on the active map of `shell`, as `(low, high)` pairs.
async fn connections(shell: &Shell<Recorder>) -> Vec<(u32, u32)> {
    let view = shell.get_active_map_view().await.unwrap().map.unwrap();
    view.connections.iter().map(|c| (c.a, c.b)).collect()
}

#[tokio::test]
async fn presence_shown_hides_a_characters_location_and_ship_from_its_peers() {
    let pair = Pair::new().await;
    pair.log_in(ARR, "Arr Glarks", J123555).await;
    pair.in_b(ARR, "A's character in B", |c| c.system_id == Some(J123555))
        .await;
    let switch = |shell: &Shell<Recorder>| {
        shell
            .get_characters()
            .characters
            .into_iter()
            .find(|c| c.character_id == CharacterId(ARR))
            .unwrap()
            .switches
            .into_iter()
            .find(|s| s.map_id == pair.map)
            .unwrap()
    };
    assert_eq!(
        switch(&pair.a).presence_shown,
        PresenceShown {
            location: true,
            ship: ShipShown::WithName,
        },
        "everything is shown at first"
    );

    let hidden = PresenceShown {
        location: false,
        ship: ShipShown::WithoutName,
    };
    pair.a
        .set_presence_shown(CharacterId(ARR), pair.map.clone(), hidden)
        .await
        .unwrap();
    assert_eq!(switch(&pair.a).presence_shown, hidden);
    let seen = pair
        .in_b(ARR, "A's character with its location hidden", |c| {
            c.location_hidden
        })
        .await;
    assert!(seen.online, "still online");
    assert_eq!(seen.system_id, None, "on no system's card");
    assert_eq!(seen.system_name, None);
    assert!(!seen.ship_hidden);
    assert_eq!(seen.ship_type_name.as_deref(), Some("Heron"));
    assert_eq!(seen.ship_name, None);

    // A's own view is unchanged.
    let ours = pair.a.get_presence().characters;
    assert_eq!(ours[0].system_id, Some(J123555));
    assert!(!ours[0].location_hidden);
    assert_eq!(ours[0].ship_name.as_deref(), Some("Scout"));

    // Its jumps still go into the map.
    pair.sso.update_character(ARR, |p| p.solar_system_id = JITA);
    pair.poll_a().await;
    assert_eq!(connections(&pair.a).await, [(JITA, J123555)]);
    eventually("A's jump in B's map", || async {
        (connections(&pair.b).await == [(JITA, J123555)]).then_some(())
    })
    .await;
    let seen = pair.in_b(ARR, "A's character", |_| true).await;
    assert_eq!(seen.system_id, None, "still hidden after the jump");

    pair.a
        .set_presence_shown(
            CharacterId(ARR),
            pair.map.clone(),
            PresenceShown {
                location: true,
                ship: ShipShown::Hidden,
            },
        )
        .await
        .unwrap();
    let seen = pair
        .in_b(ARR, "A's character with its ship hidden", |c| c.ship_hidden)
        .await;
    assert!(!seen.location_hidden);
    assert_eq!(seen.system_id, Some(JITA));
    assert_eq!(seen.ship_type_name, None);
    assert_eq!(seen.ship_name, None);
    pair.a.shutdown().await;
    pair.b.shutdown().await;
}
