//! The J-space system an online character is in has a card although nothing
//! else puts it on the map (#607), in its own installation and in its peers'.
//! Presence writes nothing; the first edit there adds the system.
//! Installations share an in-memory network instead of Tor.

use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use crate::common::kill_world::{KillWorld, MINUTE};
use crate::common::{
    FakeClipboard, Recorder, eventually, invite, offline_login, open_on_network, sso_login,
};
use polarized_app::topic::{
    ActiveMapView, CharacterId, Kills, MapView, Notice, PresenceShown, RemovalChoice, ShipShown,
    SystemCard, UiMapId,
};
use polarized_app::{Clipboard, ErrorKind, Shell};
use polarized_esi::fake::{FakeCharacter, FakeSso, MemoryKeychain};
use polarized_runtime::MemoryNetwork;

const ARR: u64 = 2112625428;
const BEE: u64 = 2112625429;
/// The map's home.
const J123555: u32 = 31000709;
/// Not on the map.
const J105443: u32 = 31000007;
const JITA: u32 = 30000142;

const SCAN: &str = "ABC-123\tCosmic Signature\tWormhole\tUnstable Wormhole\t100.0%\t4.21 AU\n\
DEF-456\tCosmic Signature\tGas Site\tBarren Perimeter Reservoir\t100.0%\t18.04 AU\n";

/// A (with the fake EVE) creates a map with home J123555, and B joins it.
struct Pair {
    sso: FakeSso,
    a: Shell<Recorder>,
    b: Shell<Recorder>,
    map: UiMapId,
    /// The time A's next poll pretends it is.
    clock: Mutex<SystemTime>,
    _dir: tempfile::TempDir,
}

impl Pair {
    async fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let network = MemoryNetwork::new();
        let sso = FakeSso::start().await;
        let login = sso_login(&sso, Arc::new(MemoryKeychain::default()));
        let a = open_on_network(&dir.path().join("a"), &network, login).await;
        let map = a.create_map("Chain".into()).await.unwrap();
        a.add_home(map.clone(), J123555).await.unwrap();
        let invite = invite(&a, &map).await;
        let b = open_on_network(&dir.path().join("b"), &network, offline_login()).await;
        b.join_map(invite).await.unwrap();
        let pair = Self {
            sso,
            a,
            b,
            map,
            clock: Mutex::new(SystemTime::now()),
            _dir: dir,
        };
        pushed(&pair.b, "the map in B", |v| card(v, J123555).is_some()).await;
        pair
    }

    /// Logs a character in to A, flying in space in `system`.
    async fn log_in(&self, id: u64, name: &str, system: u32) {
        self.sso.set_character(id, FakeCharacter::in_space(system));
        self.sso.will_log_in(id, name);
        self.a.login_character().await.unwrap();
        self.poll_a(5).await;
    }

    /// Character `id` logs on to EVE or off, and A hears of it.
    async fn set_online(&self, id: u64, online: bool) {
        self.sso.update_character(id, |c| c.online = online);
        // ESI's online state is asked for less often than the location.
        self.poll_a(120).await;
    }

    /// A polls the fake ESI, `secs` after its last poll.
    async fn poll_a(&self, secs: u64) {
        let at = {
            let mut clock = self.clock.lock().unwrap();
            *clock += Duration::from_secs(secs);
            *clock
        };
        self.a.poll_characters_at(at).await;
    }

    async fn shutdown(self) {
        self.a.shutdown().await;
        self.b.shutdown().await;
    }
}

/// Waits for a view pushed to `shell` for which `check` holds.
async fn pushed(shell: &Shell<Recorder>, what: &str, check: impl Fn(&MapView) -> bool) -> MapView {
    eventually(what, || async {
        let view = shell.sink().last::<ActiveMapView>()?.map?;
        check(&view).then_some(view)
    })
    .await
}

fn card(view: &MapView, system: u32) -> Option<&SystemCard> {
    view.systems.iter().find(|s| s.id == system)
}

/// The sig IDs on `system`'s card, if it has one.
fn sig_ids(view: &MapView, system: u32) -> Option<Vec<&str>> {
    let signatures = &card(view, system)?.signatures;
    Some(signatures.iter().map(|s| s.sig_id.as_str()).collect())
}

fn is_scanned(view: &MapView, system: u32) -> bool {
    sig_ids(view, system) == Some(vec!["ABC-123", "DEF-456"])
}

#[tokio::test]
async fn the_system_of_an_online_character_has_a_card_while_it_is_there() {
    let pair = Pair::new().await;
    let (a, b) = (&pair.a, &pair.b);

    pair.log_in(ARR, "Arr Glarks", J105443).await;
    let shown = pushed(a, "the card in A", |v| card(v, J105443).is_some()).await;
    assert_eq!(shown.selected, Some(J105443), "it is followed");
    assert_eq!(shown.followed.unwrap().system, J105443);
    pushed(b, "the card in B", |v| card(v, J105443).is_some()).await;

    let selected = Some(J105443);
    (a.paste_scan(pair.map.clone(), selected, SCAN.into()))
        .await
        .unwrap();
    pushed(a, "the scan in A", |v| is_scanned(v, J105443)).await;
    pushed(b, "the scan in B", |v| is_scanned(v, J105443)).await;

    pair.set_online(ARR, false).await;
    pushed(a, "the card to go in A", |v| card(v, J105443).is_none()).await;
    pushed(b, "the card to go in B", |v| card(v, J105443).is_none()).await;

    pair.set_online(ARR, true).await;
    pushed(a, "the scanned card back in A", |v| is_scanned(v, J105443)).await;
    pushed(b, "the scanned card back in B", |v| is_scanned(v, J105443)).await;
    pair.shutdown().await;
}

#[tokio::test]
async fn a_character_in_k_space_gives_no_card() {
    let pair = Pair::new().await;
    pair.log_in(ARR, "Arr Glarks", JITA).await;

    let shown = pair.a.get_active_map_view().await.unwrap().map.unwrap();
    assert!(card(&shown, JITA).is_none());
    assert_eq!(shown.selected, None);
    let pasted = pair.a.paste_scan(pair.map.clone(), Some(JITA), SCAN.into());
    pasted.await.unwrap();
    let told = pair.a.sink().last::<Notice>().unwrap();
    assert!(matches!(told, Notice::PasteIgnored { .. }), "{told:?}");
    pair.shutdown().await;
}

#[tokio::test]
async fn a_hidden_location_gives_only_its_own_installation_a_card() {
    let pair = Pair::new().await;
    let (a, b) = (&pair.a, &pair.b);
    pair.log_in(ARR, "Arr Glarks", J105443).await;
    pushed(b, "the card in B", |v| card(v, J105443).is_some()).await;

    let hidden = PresenceShown {
        location: false,
        ship: ShipShown::WithName,
    };
    a.set_presence_shown(CharacterId(ARR), pair.map.clone(), hidden)
        .await
        .unwrap();

    pushed(b, "the card to go in B", |v| card(v, J105443).is_none()).await;
    let ours = a.get_active_map_view().await.unwrap().map.unwrap();
    assert!(card(&ours, J105443).is_some());
    pair.shutdown().await;
}

#[tokio::test]
async fn being_in_a_system_writes_nothing_and_any_edit_there_adds_it() {
    let pair = Pair::new().await;
    let (a, b) = (&pair.a, &pair.b);
    pair.log_in(ARR, "Arr Glarks", J105443).await;
    // B edits it too, although the character is A's.
    pushed(b, "the card in B", |v| card(v, J105443).is_some()).await;
    // Only a system in the map can be unpinned.
    assert!(b.unpin_system(pair.map.clone(), J105443).await.is_err());

    (b.set_label(pair.map.clone(), J105443, Some("Staging".into())))
        .await
        .unwrap();

    let labelled =
        |v: &MapView| card(v, J105443).is_some_and(|c| c.label.as_deref() == Some("Staging"));
    pushed(a, "the label in A", labelled).await;
    b.pin_system(pair.map.clone(), J105443).await.unwrap();
    pushed(b, "the pin in B", |v| {
        card(v, J105443).is_some_and(|c| c.pinned)
    })
    .await;
    b.unpin_system(pair.map.clone(), J105443).await.unwrap();
    let unpinned = |v: &MapView| labelled(v) && card(v, J105443).is_some_and(|c| !c.pinned);
    pushed(b, "the card still in B", unpinned).await;
    pair.shutdown().await;
}

#[tokio::test]
async fn an_occupied_system_keeps_its_card_when_it_is_removed_and_an_edit_restores_it() {
    let pair = Pair::new().await;
    let (a, b, map) = (&pair.a, &pair.b, &pair.map);
    a.connect(map.clone(), J123555, J105443).await.unwrap();
    pair.log_in(ARR, "Arr Glarks", J105443).await;
    a.paste_scan(map.clone(), None, SCAN.into()).await.unwrap();
    let connected = |v: &MapView| is_scanned(v, J105443) && v.connections.len() == 1;
    let connection = pushed(a, "the chain in A", connected).await.connections[0]
        .id
        .clone();
    pushed(b, "the chain in B", connected).await;
    a.select_system(map.clone(), Some(J105443)).await.unwrap();

    (a.preview_connection_removal(map.clone(), connection, None))
        .await
        .unwrap();
    a.confirm_removal(map.clone(), RemovalChoice::Remove)
        .await
        .unwrap();

    let alone = |v: &MapView| is_scanned(v, J105443) && v.connections.is_empty();
    let shown = pushed(a, "the card alone in A", alone).await;
    assert_eq!(shown.selected, Some(J105443), "it hasn't left the view");
    pushed(b, "the card alone in B", alone).await;

    // An edit of what the removed system still has. Only a system that isn't
    // removed can be.
    let rename = a.set_signature_name(map.clone(), J105443, "DEF-456".into(), Some("Gas".into()));
    rename.await.unwrap();
    let renamed = |v: &MapView| {
        card(v, J105443)
            .is_some_and(|c| (c.signatures.iter()).any(|s| s.name.as_deref() == Some("Gas")))
    };
    pushed(a, "the restored system in A", renamed).await;
    pushed(b, "the restored system in B", renamed).await;
    pair.shutdown().await;
}

#[tokio::test]
async fn a_system_removed_before_the_update_stays_removed_until_it_is_added_again() {
    let pair = Pair::new().await;
    let (a, map) = (&pair.a, &pair.map);
    let view = async || a.get_active_map_view().await.unwrap().map.unwrap();
    pair.log_in(ARR, "Arr Glarks", J105443).await;
    a.paste_scan(map.clone(), None, SCAN.into()).await.unwrap();
    a.mark_system_removed(map.clone(), J105443).await.unwrap();

    // Someone logging in there sees its card, but doesn't bring it back.
    pair.set_online(ARR, false).await;
    assert!(card(&view().await, J105443).is_none());
    pair.set_online(ARR, true).await;
    assert!(is_scanned(&view().await, J105443));
    pair.set_online(ARR, false).await;
    let label = a.set_label(map.clone(), J105443, Some("Staging".into()));
    let refused = label.await.unwrap_err();
    assert_eq!(
        refused.kind,
        ErrorKind::InvalidArgument,
        "it isn't on the map"
    );

    a.connect(map.clone(), J123555, J105443).await.unwrap();
    let added = view().await;
    assert!(is_scanned(&added, J105443), "with what it had");
    assert_eq!(added.connections.len(), 1);
    pair.shutdown().await;
}

#[tokio::test]
async fn a_removed_system_loses_its_card_when_its_last_character_leaves() {
    let pair = Pair::new().await;
    let (a, map) = (&pair.a, &pair.map);
    a.connect(map.clone(), J123555, J105443).await.unwrap();
    pair.log_in(ARR, "Arr Glarks", J105443).await;
    pair.log_in(BEE, "Bee", J105443).await;
    let shown = a.get_active_map_view().await.unwrap().map.unwrap();
    (a.preview_connection_removal(map.clone(), shown.connections[0].id.clone(), None))
        .await
        .unwrap();
    a.confirm_removal(map.clone(), RemovalChoice::Remove)
        .await
        .unwrap();

    pair.set_online(ARR, false).await;
    let shown = a.get_active_map_view().await.unwrap().map.unwrap();
    assert!(card(&shown, J105443).is_some(), "Bee is still there");

    pair.set_online(BEE, false).await;
    pushed(a, "the card to go", |v| card(v, J105443).is_none()).await;
    pair.shutdown().await;
}

#[tokio::test]
async fn a_scan_read_from_the_clipboard_goes_into_the_system_its_character_is_in() {
    let pair = Pair::new().await;
    let a = &pair.a;
    let mut clipboard = FakeClipboard::default();
    a.watch_clipboard_every(clipboard.clone(), Duration::from_millis(10));
    // What the clipboard holds at the first read is old. Once the invite is
    // on it, it has been read.
    a.copy_invite(pair.map.clone()).await.unwrap();
    pair.log_in(ARR, "Arr Glarks", J105443).await;

    clipboard.write_text(SCAN).unwrap();

    pushed(a, "the scan in A", |v| is_scanned(v, J105443)).await;
    pair.shutdown().await;
}

/// B hears of the kill before A's character is there, and of the character
/// only from A.
#[tokio::test]
async fn kills_show_in_a_system_while_a_peers_character_is_in_it() {
    let world = KillWorld::new().await;
    let sso = FakeSso::start().await;
    let login = sso_login(&sso, Arc::new(MemoryKeychain::default()));
    let a = (world.open_with("a", None, Duration::ZERO, login)).await;
    let map = a.create_map("Chain".into()).await.unwrap();
    a.add_home(map.clone(), J123555).await.unwrap();
    let b = world.reader("b", Duration::ZERO).await;
    b.join_map(invite(&a, &map).await).await.unwrap();
    pushed(&b, "the map in B", |v| card(v, J123555).is_some()).await;
    let number = (world.zkillboard).publish(world.kill(1, J105443, MINUTE));
    // B first waits 2 minutes for A to read the feed.
    let [asked] = world.run(3 * MINUTE, [&b]).await;
    assert!(asked.contains(&Some(number + 1)), "{asked:?}");
    assert_eq!(b.get_kills().systems, vec![]);
    let kills_in = async |systems: &[u32]| {
        eventually(&format!("kills in {systems:?} in B"), || async {
            let pushed = b.sink().last::<Kills>()?.systems;
            let ids: Vec<u32> = pushed.iter().map(|s| s.system_id).collect();
            (ids == systems).then_some(())
        })
        .await;
    };

    sso.set_character(ARR, FakeCharacter::in_space(J105443));
    sso.will_log_in(ARR, "Arr Glarks");
    a.login_character().await.unwrap();
    a.poll_characters_at(world.now()).await;
    kills_in(&[J105443]).await;

    sso.update_character(ARR, |c| c.online = false);
    a.poll_characters_at(world.now() + 2 * MINUTE).await;
    kills_in(&[]).await;
    a.shutdown().await;
    b.shutdown().await;
}
