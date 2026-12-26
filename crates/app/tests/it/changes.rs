//! Which topics each change pushes (#439): after a change, the last value
//! pushed for each topic it affects is what the topic's `get_*` command
//! returns, and the map view, which the UI lays out on every push, is
//! pushed no more often than it has to be.

use std::fmt::Debug;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

use crate::common::{Recorder, eventually, invite, sso_login};
use polarized_app::topic::{
    ActiveMapPeers, ActiveMapView, CharacterId, Characters, Installation, Maps, Notice, PolicyIds,
    Presence, ScanGroup, SignatureGroup, SwitchOutcome, UiMapId,
};
use polarized_app::{Network, OpenOptions, Shell, TorStatus, UiEvent};
use polarized_esi::fake::{FakeCharacter, FakeSso, MemoryKeychain};
use polarized_runtime::MemoryNetwork;
use tokio::sync::watch;

const ARR: u64 = 2112625428;
const BEE: u64 = 2112625429;
const CORP: u32 = 109299958;
const J123555: u32 = 31000709;
const J105443: u32 = 31000007;

/// The last push of `E`, which must have been pushed.
fn last<E: UiEvent>(shell: &Shell<Recorder>) -> E {
    let pushed = shell.sink().last::<E>();
    pushed.unwrap_or_else(|| panic!("{} wasn't pushed", E::NAME))
}

/// How many times the map view was pushed.
fn views(shell: &Shell<Recorder>) -> usize {
    shell.sink().all::<ActiveMapView>().len()
}

/// Waits until nothing has been pushed for longer than the pushers hold
/// changes back (`presence` for a second, the map view for less).
///
/// A push waits for the map, which answers nobody while it writes to a slow
/// disk. So the time only counts while the map answers us.
async fn settle(shell: &Shell<Recorder>) {
    const QUIET: Duration = Duration::from_millis(2500);
    const HELD_UP: Duration = Duration::from_millis(200);
    let pushed = || shell.sink().0.lock().unwrap().len();
    let (mut seen, mut since) = (pushed(), Instant::now());
    while since.elapsed() < QUIET {
        let asked = Instant::now();
        tokio::time::sleep(Duration::from_millis(20)).await;
        shell.get_active_map_view().await.unwrap();
        if pushed() != seen || asked.elapsed() > HELD_UP {
            (seen, since) = (pushed(), Instant::now());
        }
    }
}

/// Forgets every push so far, once they have all come.
async fn start_over(shell: &Shell<Recorder>) {
    settle(shell).await;
    shell.sink().clear();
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
        let login = sso_login(&self.sso, Arc::new(MemoryKeychain::default()));
        Shell::open_with(
            self.dir.path().join(name),
            Recorder::default(),
            login,
            options,
        )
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
#[track_caller]
fn maps_were_pushed(shell: &Shell<Recorder>) {
    same(last::<Installation>(shell), shell.get_installation());
    same(last::<Maps>(shell), shell.get_maps());
    same(last::<ActiveMapPeers>(shell), shell.get_active_map_peers());
}

/// The map view and `presence` were pushed as they are.
async fn map_was_pushed(shell: &Shell<Recorder>) {
    view_was_pushed(shell).await;
    same(last::<Presence>(shell), shell.get_presence());
}

async fn view_was_pushed(shell: &Shell<Recorder>) {
    same(
        last::<ActiveMapView>(shell),
        shell.get_active_map_view().await.unwrap(),
    );
}

#[track_caller]
fn characters_were_pushed(shell: &Shell<Recorder>) {
    same(last::<Characters>(shell), shell.get_characters());
}

async fn switch(shell: &Shell<Recorder>, id: u64, map: &UiMapId, on: bool) {
    let outcome = shell
        .set_character_switch(CharacterId(id), map.clone(), on)
        .await
        .unwrap();
    assert_eq!(outcome, SwitchOutcome::Switched);
}

/// The map view was pushed at least once, and at most `most` times.
/// One push shows most changes; a second combines what follows within the
/// window, such as a joined map's arrival.
#[track_caller]
fn views_at_most(shell: &Shell<Recorder>, most: usize) {
    let views = views(shell);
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
    start_over(&shell).await;

    shell.create_map("Chain".into()).await.unwrap();
    settle(&shell).await;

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
    let invite = invite(&host, &map).await;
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
    start_over(&shell).await;

    shell.join_map(invite).await.unwrap();
    settle(&shell).await;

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
    start_over(&shell).await;

    shell.join_map(invite).await.unwrap();
    eventually("the map to arrive", async || {
        shell.get_maps().maps[0].arrived.then_some(())
    })
    .await;
    settle(&shell).await;

    maps_were_pushed(&shell);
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
    start_over(&shell).await;

    shell.leave_map(map).await.unwrap();
    settle(&shell).await;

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
    start_over(&shell).await;

    shell.set_active_map(home).await.unwrap();
    settle(&shell).await;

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
    start_over(&shell).await;

    shell.rename_map(map, "Old chain".into()).await.unwrap();
    settle(&shell).await;

    same(last::<Maps>(&shell), shell.get_maps());
    same(last::<ActiveMapPeers>(&shell), shell.get_active_map_peers());
    shell.shutdown().await;
}

/// Pastes a scan of J123555 that lists the wormhole signatures `sigs`.
async fn paste(shell: &Shell<Recorder>, map: &UiMapId, sigs: &[&str]) {
    let scan: Vec<String> = sigs
        .iter()
        .map(|sig| format!("{sig}\tCosmic Signature\tWormhole\t\t100.0%\t1.00 AU"))
        .collect();
    shell
        .paste_scan(map.clone(), Some(J123555), scan.join("\n"))
        .await
        .unwrap();
    assert!(matches!(
        last::<Notice>(shell),
        Notice::PasteAccepted { .. }
    ));
}

/// Changes what this installation shows on `map`, without writing to the
/// map: the selection, a prompt and a removal preview.
async fn change_what_is_shown(shell: &Shell<Recorder>, map: &UiMapId) {
    let link = format!("{J105443}:{J123555}");
    let select = shell.select_system(map.clone(), Some(J105443));
    select.await.unwrap();
    settle(shell).await;
    let dismiss = shell.dismiss_signature_prompt(map.clone(), link.clone(), J123555);
    dismiss.await.unwrap();
    settle(shell).await;
    shell
        .preview_connection_removal(map.clone(), link, None)
        .await
        .unwrap();
    settle(shell).await;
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
    start_over(&shell).await;

    change_what_is_shown(&shell, &map).await;

    view_was_pushed(&shell).await;
    let view = shell.get_active_map_view().await.unwrap().map.unwrap();
    assert!(view.removal.is_some());
    assert_eq!(view.selected, Some(J105443));
    assert_eq!(views(&shell), 3, "one for each change");
    start_over(&shell).await;

    shell.cancel_removal(map).await.unwrap();
    settle(&shell).await;

    view_was_pushed(&shell).await;
    views_at_most(&shell, 1);
    shell.shutdown().await;
}

#[tokio::test]
async fn an_offer_and_a_prompt_on_the_active_map_push_its_view() {
    let world = World::new().await;
    let shell = world.open("a").await;
    let map = connected_map(&shell, "Chain").await;
    paste(&shell, &map, &["ABC-123", "DEF-456"]).await;
    let prompts = shell
        .get_active_map_view()
        .await
        .unwrap()
        .map
        .unwrap()
        .prompts;
    assert_eq!(prompts.len(), 1, "which one leads to J105443");
    start_over(&shell).await;

    // The same signature again: only the offer to remove the other is new.
    paste(&shell, &map, &["ABC-123"]).await;
    settle(&shell).await;

    view_was_pushed(&shell).await;
    start_over(&shell).await;

    let view = shell.get_active_map_view().await.unwrap().map.unwrap();
    let card = view.systems.iter().find(|s| s.id == J123555).unwrap();
    let shown = card.offered_for_removal.as_ref().unwrap().id;
    let dismiss = shell.dismiss_removal_offer(map.clone(), J123555, shown);
    dismiss.await.unwrap();
    settle(&shell).await;

    view_was_pushed(&shell).await;
    let systems = last::<ActiveMapView>(&shell).map.unwrap().systems;
    assert!(systems.iter().all(|s| s.offered_for_removal.is_none()));
    views_at_most(&shell, 1);
    start_over(&shell).await;

    let dismiss = shell.dismiss_signature_prompt(map, prompts[0].connection.clone(), J123555);
    dismiss.await.unwrap();
    settle(&shell).await;

    view_was_pushed(&shell).await;
    assert!(
        last::<ActiveMapView>(&shell)
            .map
            .unwrap()
            .prompts
            .is_empty()
    );
    views_at_most(&shell, 1);
    shell.shutdown().await;
}

#[tokio::test]
async fn a_change_to_a_map_that_isnt_active_pushes_no_view() {
    let world = World::new().await;
    let shell = world.open("a").await;
    let map = connected_map(&shell, "Chain").await;
    shell.create_map("Home".into()).await.unwrap();
    start_over(&shell).await;

    change_what_is_shown(&shell, &map).await;
    shell.cancel_removal(map.clone()).await.unwrap();
    // A paste, its offer and its prompt, and edits to the map itself.
    paste(&shell, &map, &["ABC-123"]).await;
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
    settle(&shell).await;

    assert_eq!(views(&shell), 0);
    shell.shutdown().await;
}

#[tokio::test]
async fn logging_a_character_in_and_out_pushes_every_topic_it_is_in() {
    let world = World::new().await;
    let shell = world.open("a").await;
    shell.create_map("Chain".into()).await.unwrap();
    start_over(&shell).await;

    world.log_in(&shell, ARR, "Arr Glarks").await;
    settle(&shell).await;

    characters_were_pushed(&shell);
    same(last::<ActiveMapPeers>(&shell), shell.get_active_map_peers());
    map_was_pushed(&shell).await;
    views_at_most(&shell, 2);
    start_over(&shell).await;

    shell.logout_character(CharacterId(ARR)).await.unwrap();
    settle(&shell).await;

    characters_were_pushed(&shell);
    same(last::<ActiveMapPeers>(&shell), shell.get_active_map_peers());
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
        start_over(&shell).await;

        switch(&shell, ARR, &map, on).await;
        settle(&shell).await;

        characters_were_pushed(&shell);
        let peers = shell.get_active_map_peers();
        let shown_as = &peers.gate.as_ref().unwrap().shown_as;
        assert_eq!(shown_as.contains(&"Arr Glarks".to_owned()), on);
        same(last::<ActiveMapPeers>(&shell), peers);
        map_was_pushed(&shell).await;
        views_at_most(&shell, 1);
    }
    shell.shutdown().await;
}

#[tokio::test]
async fn a_jump_through_a_hole_on_the_map_pushes_the_view_once() {
    let world = World::new().await;
    let shell = world.open("a").await;
    let map = connected_map(&shell, "Chain").await;
    let start = SystemTime::now();
    world.log_in(&shell, ARR, "Arr Glarks").await;
    // A collapsed hole is still on the map, whichever way it is jumped.
    let hole = format!("{J105443}:{J123555}");
    for (to, collapsed, after) in [(J105443, false, 60), (J123555, true, 120)] {
        if collapsed {
            let mark = shell.mark_collapsed(map.clone(), hole.clone());
            mark.await.unwrap();
        }
        // A jump is only told from two sightings close together.
        let seen = start + Duration::from_secs(after);
        shell.poll_characters_at(seen).await;
        start_over(&shell).await;

        world.sso.update_character(ARR, |c| c.solar_system_id = to);
        shell
            .poll_characters_at(seen + Duration::from_secs(5))
            .await;
        settle(&shell).await;

        map_was_pushed(&shell).await;
        let view = last::<ActiveMapView>(&shell).map.unwrap();
        assert_eq!(view.selected, Some(to), "the selection follows the jump");
        views_at_most(&shell, 1);
    }
    shell.shutdown().await;
}
