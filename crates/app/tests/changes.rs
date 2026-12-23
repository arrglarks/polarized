//! Which topics each change pushes (#439): after a change, the last value
//! pushed for each topic it affects is what the topic's `get_*` command
//! returns, and the map view, which the UI lays out on every push, is
//! pushed no more often than it has to be.

use std::any::Any;
use std::fmt::Debug;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

use polarized_app::topic::{
    ActiveMapPeers, ActiveMapView, CharacterId, Characters, Installation, Maps, PolicyIds,
    Presence, ScanGroup, SignatureGroup, SwitchOutcome, UiMapId,
};
use polarized_app::{Clipboard, Login, Network, OpenOptions, Shell, Sink, TorStatus, UiEvent};
use polarized_esi::fake::{FakeCharacter, FakeSso, MemoryKeychain};
use polarized_runtime::MemoryNetwork;
use tokio::sync::watch;

const ARR: u64 = 2112625428;
const BEE: u64 = 2112625429;
const CORP: u32 = 109299958;
const J123555: u32 = 31000709;
const J105443: u32 = 31000007;

/// Records every push, in order, and when the last one came.
#[derive(Default)]
struct Recorder(Mutex<Pushes>);

#[derive(Default)]
struct Pushes {
    all: Vec<(&'static str, Box<dyn Any + Send>)>,
    last_at: Option<Instant>,
}

impl Sink for Recorder {
    fn emit<E: UiEvent>(&self, event: &E) {
        let mut pushes = self.0.lock().unwrap();
        pushes.all.push((E::NAME, Box::new(event.clone())));
        pushes.last_at = Some(Instant::now());
    }
}

impl Recorder {
    fn all<E: UiEvent>(&self) -> Vec<E> {
        let pushes = self.0.lock().unwrap();
        pushes
            .all
            .iter()
            .filter(|(name, _)| *name == E::NAME)
            .map(|(_, value)| value.downcast_ref::<E>().unwrap().clone())
            .collect()
    }

    /// The last push of `E`, which must have been pushed.
    fn last<E: UiEvent>(&self) -> E {
        let pushed = self.all::<E>().pop();
        pushed.unwrap_or_else(|| panic!("{} wasn't pushed", E::NAME))
    }

    /// How many times the map view was pushed.
    fn views(&self) -> usize {
        self.all::<ActiveMapView>().len()
    }

    /// Waits until nothing has been pushed for longer than the pushers hold
    /// changes back (`presence` for a second, the map view for less), with
    /// time to spare for a slow disk.
    async fn settle(&self) {
        const QUIET: Duration = Duration::from_millis(2500);
        let start = Instant::now();
        loop {
            let last_at = self.0.lock().unwrap().last_at;
            let quiet = last_at.unwrap_or(start).max(start).elapsed();
            if quiet >= QUIET {
                return;
            }
            tokio::time::sleep(QUIET - quiet).await;
        }
    }

    /// Forgets every push so far, once they have all come.
    async fn start_over(&self) {
        self.settle().await;
        self.0.lock().unwrap().all.clear();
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

/// A fake EVE and a network without Tor, where Arr and Bee are in the
/// allowed corp.
struct World {
    sso: FakeSso,
    network: MemoryNetwork,
    dir: tempfile::TempDir,
}

impl World {
    async fn new() -> Self {
        let sso = FakeSso::start().await;
        sso.set_affiliation(ARR, CORP, None);
        sso.set_affiliation(BEE, CORP, None);
        Self {
            sso,
            network: MemoryNetwork::new(),
            dir: tempfile::tempdir().unwrap(),
        }
    }

    async fn open(&self, name: &str) -> Shell<Recorder> {
        let dir: &Path = &self.dir.path().join(name);
        let login = Login {
            config: self.sso.config(),
            esi: self.sso.esi_config(),
            keychain: Arc::new(MemoryKeychain::default()),
            browser: Arc::new(self.sso.browser()),
        };
        let (_tor, tor) = watch::channel(TorStatus::Ready);
        let options = OpenOptions {
            network: Network {
                transport: Arc::new(self.network.transport()),
                tor,
            },
            // Long enough that a slow machine doesn't split a burst.
            combine_window: Duration::from_millis(500),
            ..OpenOptions::default()
        };
        Shell::open_with(dir, Recorder::default(), login, options)
            .await
            .unwrap()
    }

    /// Logs a character in to `shell`, flying in space in J123555.
    async fn log_in(&self, shell: &Shell<Recorder>, id: u64, name: &str) {
        self.sso.set_character(id, FakeCharacter::in_space(J123555));
        self.sso.will_log_in(id, name);
        shell.login_character().await.unwrap();
        shell.poll_characters_at(SystemTime::now()).await;
    }

    /// A gated map Arr and Bee are allowed on, with both gate logins done.
    async fn gated_map(&self, shell: &Shell<Recorder>) -> UiMapId {
        let policy = PolicyIds {
            corp_ids: vec![CORP],
            alliance_ids: vec![],
        };
        let map = shell
            .create_gated_map("Night Ops".into(), policy)
            .await
            .unwrap();
        for (id, name) in [(ARR, "Arr Glarks"), (BEE, "Bee")] {
            self.sso.will_log_in(id, name);
            shell.gate_login_character(CharacterId(id)).await.unwrap();
        }
        map
    }
}

/// Checks that the last push of a topic is what its `get_*` returns now.
#[track_caller]
fn same<T: PartialEq + Debug>(pushed: T, got: T) {
    assert_eq!(pushed, got, "the last push is out of date");
}

/// `installation`, `maps` and `active_map_peers` were pushed as they are.
fn maps_were_pushed(shell: &Shell<Recorder>) {
    let sink = shell.sink();
    same(sink.last::<Installation>(), shell.get_installation());
    same(sink.last::<Maps>(), shell.get_maps());
    same(sink.last::<ActiveMapPeers>(), shell.get_active_map_peers());
}

/// The map view and `presence` were pushed as they are.
async fn map_was_pushed(shell: &Shell<Recorder>) {
    view_was_pushed(shell).await;
    same(shell.sink().last::<Presence>(), shell.get_presence());
}

async fn view_was_pushed(shell: &Shell<Recorder>) {
    same(
        shell.sink().last::<ActiveMapView>(),
        shell.get_active_map_view().await.unwrap(),
    );
}

fn characters_were_pushed(shell: &Shell<Recorder>) {
    same(shell.sink().last::<Characters>(), shell.get_characters());
}

async fn switch(shell: &Shell<Recorder>, id: u64, map: &UiMapId, on: bool) {
    let outcome = shell
        .set_character_switch(CharacterId(id), map.clone(), on)
        .await
        .unwrap();
    assert_eq!(outcome, SwitchOutcome::Switched);
}

/// The map view was pushed at least once, and at most `most` times.
/// Each `most` is what the code before #439 pushed.
#[track_caller]
fn views_at_most(shell: &Shell<Recorder>, most: usize) {
    let views = shell.sink().views();
    assert!(
        (1..=most).contains(&views),
        "{views} pushes, not 1..={most}"
    );
}

#[tokio::test]
async fn creating_a_map_pushes_every_topic_it_is_in() {
    let world = World::new().await;
    let shell = world.open("a").await;
    world.log_in(&shell, ARR, "Arr Glarks").await;
    shell.sink().start_over().await;

    shell.create_map("Chain".into()).await.unwrap();
    shell.sink().settle().await;

    maps_were_pushed(&shell);
    characters_were_pushed(&shell);
    map_was_pushed(&shell).await;
    views_at_most(&shell, 1);
    shell.shutdown().await;
}

/// A map someone else made, and its invite.
async fn invited(world: &World) -> (Shell<Recorder>, String) {
    let host = world.open("host").await;
    let map = connected_map(&host, "Chain").await;
    let clipboard = FakeClipboard::default();
    host.watch_clipboard_every(clipboard.clone(), Duration::from_millis(10));
    host.copy_invite(map).await.unwrap();
    let invite = clipboard.0.lock().unwrap().clone().unwrap();
    (host, invite)
}

#[tokio::test]
async fn joining_a_map_pushes_every_topic_it_is_in() {
    let world = World::new().await;
    let (host, invite) = invited(&world).await;
    // The map never arrives, so its arrival pushes nothing here.
    host.shutdown().await;
    let shell = world.open("a").await;
    world.log_in(&shell, ARR, "Arr Glarks").await;
    shell.create_map("Home".into()).await.unwrap();
    shell.sink().start_over().await;

    shell.join_map(invite).await.unwrap();
    shell.sink().settle().await;

    maps_were_pushed(&shell);
    characters_were_pushed(&shell);
    map_was_pushed(&shell).await;
    views_at_most(&shell, 1);
    shell.shutdown().await;
}

#[tokio::test]
async fn a_joined_map_that_arrives_pushes_every_topic_it_is_in() {
    let world = World::new().await;
    let (host, invite) = invited(&world).await;
    let shell = world.open("a").await;
    world.log_in(&shell, ARR, "Arr Glarks").await;
    shell.sink().start_over().await;

    shell.join_map(invite).await.unwrap();
    shell.sink().settle().await;

    maps_were_pushed(&shell);
    assert!(shell.get_maps().maps[0].arrived);
    characters_were_pushed(&shell);
    map_was_pushed(&shell).await;
    views_at_most(&shell, 2);
    shell.shutdown().await;
    host.shutdown().await;
}

#[tokio::test]
async fn leaving_a_map_pushes_every_topic_it_was_in() {
    let world = World::new().await;
    let shell = world.open("a").await;
    world.log_in(&shell, ARR, "Arr Glarks").await;
    shell.create_map("Home".into()).await.unwrap();
    let map = shell.create_map("Chain".into()).await.unwrap();
    shell.sink().start_over().await;

    shell.leave_map(map).await.unwrap();
    shell.sink().settle().await;

    maps_were_pushed(&shell);
    characters_were_pushed(&shell);
    map_was_pushed(&shell).await;
    views_at_most(&shell, 1);
    shell.shutdown().await;
}

#[tokio::test]
async fn switching_the_active_map_pushes_what_shows_it() {
    let world = World::new().await;
    let shell = world.open("a").await;
    world.log_in(&shell, ARR, "Arr Glarks").await;
    let home = shell.create_map("Home".into()).await.unwrap();
    shell.create_map("Chain".into()).await.unwrap();
    shell.sink().start_over().await;

    shell.set_active_map(home).await.unwrap();
    shell.sink().settle().await;

    maps_were_pushed(&shell);
    map_was_pushed(&shell).await;
    views_at_most(&shell, 1);
    shell.shutdown().await;
}

#[tokio::test]
async fn renaming_a_map_pushes_the_topics_that_list_it() {
    let world = World::new().await;
    let shell = world.open("a").await;
    let map = shell.create_map("Chain".into()).await.unwrap();
    shell.sink().start_over().await;

    shell.rename_map(map, "Old chain".into()).await.unwrap();
    shell.sink().settle().await;

    let sink = shell.sink();
    same(sink.last::<Maps>(), shell.get_maps());
    same(sink.last::<ActiveMapPeers>(), shell.get_active_map_peers());
    shell.shutdown().await;
}

/// Changes what this installation shows on `map`, without writing to the
/// map: the selection, a prompt and a removal preview.
async fn change_what_is_shown(shell: &Shell<Recorder>, map: &UiMapId) {
    let link = format!("{J105443}:{J123555}");
    let select = shell.select_system(map.clone(), Some(J105443));
    select.await.unwrap();
    shell.sink().settle().await;
    let dismiss = shell.dismiss_signature_prompt(map.clone(), link.clone(), J123555);
    dismiss.await.unwrap();
    shell.sink().settle().await;
    shell
        .preview_connection_removal(map.clone(), link, None)
        .await
        .unwrap();
    shell.sink().settle().await;
}

/// A map named `name` with a home, J123555, connected to J105443.
async fn connected_map(shell: &Shell<Recorder>, name: &str) -> UiMapId {
    let map = shell.create_map(name.into()).await.unwrap();
    shell.add_home(map.clone(), J123555).await.unwrap();
    shell.connect(map.clone(), J123555, J105443).await.unwrap();
    map
}

#[tokio::test]
async fn what_is_shown_on_the_active_map_pushes_its_view() {
    let world = World::new().await;
    let shell = world.open("a").await;
    let map = connected_map(&shell, "Chain").await;
    shell.sink().start_over().await;

    change_what_is_shown(&shell, &map).await;

    view_was_pushed(&shell).await;
    let view = shell.get_active_map_view().await.unwrap().map.unwrap();
    assert!(view.removal.is_some());
    assert_eq!(view.selected, Some(J105443));
    assert_eq!(shell.sink().views(), 3, "one for each change");
    shell.sink().start_over().await;

    shell.cancel_removal(map).await.unwrap();
    shell.sink().settle().await;

    view_was_pushed(&shell).await;
    views_at_most(&shell, 1);
    shell.shutdown().await;
}

#[tokio::test]
async fn a_change_to_a_map_that_isnt_active_pushes_no_view() {
    let world = World::new().await;
    let shell = world.open("a").await;
    let map = connected_map(&shell, "Chain").await;
    shell.create_map("Home".into()).await.unwrap();
    shell.sink().start_over().await;

    change_what_is_shown(&shell, &map).await;
    shell.cancel_removal(map.clone()).await.unwrap();
    // A paste, its offer and its prompt, and edits to the map itself.
    shell
        .paste_scan(
            map.clone(),
            Some(J123555),
            "ABC-123\tCosmic Signature\tWormhole\t\t100.0%\t1.00 AU".into(),
        )
        .await
        .unwrap();
    shell
        .add_signature(
            map.clone(),
            J123555,
            "DEF-456".into(),
            ScanGroup::Signature,
            SignatureGroup::Wormhole,
            None,
        )
        .await
        .unwrap();
    shell.pin_system(map.clone(), J105443).await.unwrap();
    shell.unpin_system(map.clone(), J105443).await.unwrap();
    shell.rename_map(map, "Old chain".into()).await.unwrap();
    shell.sink().settle().await;

    assert_eq!(shell.sink().views(), 0);
    shell.shutdown().await;
}

#[tokio::test]
async fn logging_a_character_in_and_out_pushes_every_topic_it_is_in() {
    let world = World::new().await;
    let shell = world.open("a").await;
    shell.create_map("Chain".into()).await.unwrap();
    shell.sink().start_over().await;

    world.log_in(&shell, ARR, "Arr Glarks").await;
    shell.sink().settle().await;

    let peers = |shell: &Shell<Recorder>| {
        same(
            shell.sink().last::<ActiveMapPeers>(),
            shell.get_active_map_peers(),
        );
    };
    characters_were_pushed(&shell);
    peers(&shell);
    map_was_pushed(&shell).await;
    views_at_most(&shell, 2);
    shell.sink().start_over().await;

    shell.logout_character(CharacterId(ARR)).await.unwrap();
    shell.sink().settle().await;

    characters_were_pushed(&shell);
    peers(&shell);
    map_was_pushed(&shell).await;
    views_at_most(&shell, 1);
    shell.shutdown().await;
}

#[tokio::test]
async fn switching_a_character_pushes_every_topic_it_is_in() {
    let world = World::new().await;
    let shell = world.open("a").await;
    world.log_in(&shell, ARR, "Arr Glarks").await;
    world.log_in(&shell, BEE, "Bee").await;
    let map = world.gated_map(&shell).await;
    switch(&shell, BEE, &map, true).await;

    for on in [true, false] {
        shell.sink().start_over().await;

        switch(&shell, ARR, &map, on).await;
        shell.sink().settle().await;

        characters_were_pushed(&shell);
        let peers = shell.get_active_map_peers();
        let shown_as = &peers.gate.as_ref().unwrap().shown_as;
        assert_eq!(shown_as.contains(&"Arr Glarks".to_owned()), on);
        same(shell.sink().last::<ActiveMapPeers>(), peers);
        map_was_pushed(&shell).await;
        views_at_most(&shell, 1);
    }
    shell.shutdown().await;
}
