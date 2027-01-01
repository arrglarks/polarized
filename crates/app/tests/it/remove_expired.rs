//! The option to remove expired connections automatically (#720): the switch
//! every member shares, what it asks first, and when this installation removes
//! what is due, which after a launch or a sleep isn't before a sync.

use std::path::Path;
use std::time::{Duration, SystemTime};

use crate::common::hidden_chain::{A, B, BEE, HOME, JITA, Setup, drawn, shows};
use crate::common::kill_world::released;
use crate::common::{
    Recorder, claim, eventually, invite, link, offline_login, open_on_network, undo_toasts, view,
};
use polarized_app::Shell;
use polarized_app::topic::{
    ActiveMapView, EolStage, Notice, RemoveExpired, RemoveExpiredOutcome, UiMapId, UndoAction,
    UtcMillis,
};
use polarized_runtime::MemoryNetwork;

const MINUTE: Duration = Duration::from_secs(60);
const HOUR: Duration = Duration::from_secs(3600);

async fn open(dir: &Path) -> Shell<Recorder> {
    let sink = Recorder::default();
    Shell::open(dir, sink, offline_login()).await.unwrap()
}

/// A map with home HOME and the chain HOME – A – B, and A – HOME expired.
async fn with_expired(shell: &Shell<Recorder>) -> UiMapId {
    let map = shell.create_map("Chain".into()).await.unwrap();
    shell.add_home(map.clone(), HOME).await.unwrap();
    shell.connect(map.clone(), HOME, A).await.unwrap();
    shell.connect(map.clone(), A, B).await.unwrap();
    expire(shell, &map, HOME, A).await;
    map
}

/// Has the connection `a`-`b` outlive every hole type.
async fn expire(shell: &Shell<Recorder>, map: &UiMapId, a: u32, b: u32) {
    let at = UtcMillis::from(SystemTime::now() - 49 * HOUR);
    shell
        .set_first_seen(map.clone(), link(a, b), at)
        .await
        .unwrap();
}

/// Switches the option on for `map`, saying yes if it asks.
async fn switch_on(shell: &Shell<Recorder>, map: &UiMapId) {
    shell.set_remove_expired(map.clone(), true).await.unwrap();
    shell.confirm_remove_expired(map.clone()).await.unwrap();
}

/// The connections on the active map, hidden ones left out.
async fn lines(shell: &Shell<Recorder>) -> Vec<String> {
    let view = view(shell).await;
    view.connections.into_iter().map(|c| c.id).collect()
}

// ----- The switch -----

#[tokio::test]
async fn a_new_map_has_it_off_with_no_change_time_and_keeps_what_expired() {
    let dir = tempfile::tempdir().unwrap();
    let shell = open(dir.path()).await;
    with_expired(&shell).await;

    shell.remove_expired_at(SystemTime::now()).await;

    let off = RemoveExpired {
        on: false,
        changed_at: None,
    };
    assert_eq!(view(&shell).await.remove_expired, off);
    assert_eq!(lines(&shell).await, [link(A, B), link(A, HOME)]);
    shell.shutdown().await;
}

#[tokio::test]
async fn with_nothing_due_it_goes_on_without_asking_and_off_at_once() {
    let dir = tempfile::tempdir().unwrap();
    let shell = open(dir.path()).await;
    let map = shell.create_map("Chain".into()).await.unwrap();
    shell.connect(map.clone(), HOME, A).await.unwrap();
    let before = UtcMillis::from(SystemTime::now());

    let outcome = shell.set_remove_expired(map.clone(), true).await.unwrap();

    assert_eq!(outcome, RemoveExpiredOutcome::Switched);
    let switch = view(&shell).await.remove_expired;
    assert!(switch.on);
    assert!(switch.changed_at.expect("a change time") >= before);

    let outcome = shell.set_remove_expired(map.clone(), false).await.unwrap();
    assert_eq!(outcome, RemoveExpiredOutcome::Switched);
    assert!(!view(&shell).await.remove_expired.on);
    expire(&shell, &map, HOME, A).await;
    shell.remove_expired_at(SystemTime::now()).await;
    shell.add_home(map, HOME).await.unwrap();
    assert_eq!(lines(&shell).await, [link(A, HOME)]);
    shell.shutdown().await;
}

#[tokio::test]
async fn it_asks_how_much_goes_hidden_chains_included_before_it_goes_on() {
    let dir = tempfile::tempdir().unwrap();
    let shell = open(dir.path()).await;
    let map = with_expired(&shell).await;
    // A chain that nothing anchors, with a dead connection in it.
    shell.connect(map.clone(), 31000100, JITA).await.unwrap();
    expire(&shell, &map, 31000100, JITA).await;

    let outcome = shell.set_remove_expired(map.clone(), true).await.unwrap();

    // A and B hide. The two others didn't show.
    let asks = RemoveExpiredOutcome::NeedsConfirmation {
        connections: 2,
        systems: 2,
    };
    assert_eq!(outcome, asks);
    let unchanged = view(&shell).await;
    assert!(!unchanged.remove_expired.on);
    assert_eq!(unchanged.connections.len(), 2);

    shell.confirm_remove_expired(map.clone()).await.unwrap();

    let view = view(&shell).await;
    assert!(view.remove_expired.on);
    assert_eq!(drawn(&view), [HOME]);
    shell.shutdown().await;
}

#[tokio::test]
async fn it_counts_no_systems_if_none_hide() {
    let dir = tempfile::tempdir().unwrap();
    let shell = open(dir.path()).await;
    let map = with_expired(&shell).await;
    shell.add_home(map.clone(), B).await.unwrap();

    let outcome = shell.set_remove_expired(map, true).await.unwrap();

    let asks = RemoveExpiredOutcome::NeedsConfirmation {
        connections: 1,
        systems: 0,
    };
    assert_eq!(outcome, asks);
    shell.shutdown().await;
}

// ----- What goes -----

#[tokio::test]
async fn an_expired_connection_goes_silently_with_its_signatures() {
    let dir = tempfile::tempdir().unwrap();
    let shell = open(dir.path()).await;
    let map = shell.create_map("Chain".into()).await.unwrap();
    shell.add_home(map.clone(), HOME).await.unwrap();
    shell.connect(map.clone(), HOME, A).await.unwrap();
    claim(&shell, &map, HOME, A, "ABC-123").await;
    claim(&shell, &map, A, HOME, "DEF-456").await;
    switch_on(&shell, &map).await;
    // Hides A, and is what undo goes back to.
    shell.connect(map.clone(), HOME, B).await.unwrap();
    shell
        .remove_connection(map.clone(), link(HOME, B))
        .await
        .unwrap();
    let removed = [(UndoAction::Removed { connections: 1 }, 1)];
    assert_eq!(undo_toasts(&shell), removed);
    expire(&shell, &map, HOME, A).await;
    let notices = shell.sink().all::<Notice>().len();

    shell.remove_expired_at(SystemTime::now()).await;

    let view = view(&shell).await;
    assert_eq!(drawn(&view), [HOME], "what lies beyond hides");
    assert!(view.unknowns.is_empty(), "no unknown system for ABC-123");
    assert_eq!(shell.sink().all::<Notice>().len(), notices);
    shell.shutdown().await;
}

#[tokio::test]
async fn a_character_beyond_it_holds_nothing_up_and_its_chain_stays_on_view() {
    let setup = Setup::new().await;
    let (shell, map) = setup.with_hidden_chain().await;
    shell.connect(map.clone(), HOME, A).await.unwrap();
    setup.log_in(&shell, BEE, "Bee", B).await;
    let everything = [JITA, A, B, HOME];
    shows(&shell, "the character's chain", &everything).await;
    expire(&shell, &map, HOME, A).await;

    switch_on(&shell, &map).await;

    let view = view(&shell).await;
    assert_eq!(drawn(&view), everything, "all of it still shows");
    let ids: Vec<_> = view.connections.iter().map(|c| c.id.clone()).collect();
    assert!(!ids.contains(&link(HOME, A)), "{ids:?}");
    shell.shutdown().await;
}

#[tokio::test]
async fn the_check_on_launch_removes_what_expired_while_the_app_was_closed() {
    let dir = tempfile::tempdir().unwrap();
    let shell = open(dir.path()).await;
    let map = with_expired(&shell).await;
    switch_on(&shell, &map).await;
    // So nothing is fetched from EVE-Scout.
    (shell.set_eve_scout_import(map.clone(), false))
        .await
        .unwrap();
    shell.connect(map.clone(), HOME, B).await.unwrap();
    expire(&shell, &map, HOME, B).await;
    shell.shutdown().await;
    released(dir.path()).await;

    let shell = open(dir.path()).await;
    shell.start_eve_scout();

    eventually("the expired connection to go", || async {
        (drawn(&view(&shell).await) == [HOME]).then_some(())
    })
    .await;
    shell.shutdown().await;
}

// ----- The wait for a sync -----

/// Two installations with the same map, with the option on and HOME – A – B,
/// of which nothing has expired.
struct Two {
    dir: tempfile::TempDir,
    network: MemoryNetwork,
    ours: Shell<Recorder>,
    peer: Shell<Recorder>,
    map: UiMapId,
}

impl Two {
    async fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let network = MemoryNetwork::new();
        let peer = open_on_network(&dir.path().join("peer"), &network, offline_login()).await;
        let map = peer.create_map("Chain".into()).await.unwrap();
        peer.add_home(map.clone(), HOME).await.unwrap();
        peer.connect(map.clone(), HOME, A).await.unwrap();
        peer.connect(map.clone(), A, B).await.unwrap();
        switch_on(&peer, &map).await;
        let invite = invite(&peer, &map).await;
        let ours = open_on_network(&dir.path().join("ours"), &network, offline_login()).await;
        ours.join_map(invite).await.unwrap();
        let two = Self {
            dir,
            network,
            ours,
            peer,
            map,
        };
        two.pushed("the joined map", |view| {
            view.remove_expired.on && view.connections.len() == 2
        })
        .await;
        two
    }

    /// Waits until our installation was pushed a view that `is` so.
    async fn pushed(&self, what: &str, is: impl Fn(&polarized_app::topic::MapView) -> bool) {
        eventually(what, || async {
            let view = self.ours.sink().last::<ActiveMapView>()?.map?;
            is(&view).then_some(())
        })
        .await;
    }

    /// Ours quits, and starts again.
    async fn relaunch(&mut self) {
        self.ours.shutdown().await;
        let dir = self.dir.path().join("ours");
        released(&dir).await;
        self.ours = open_on_network(&dir, &self.network, offline_login()).await;
    }

    /// Checks ours at `at` until `is` is so of its connections: a check does
    /// nothing until the sync it waits for is there.
    async fn checked_until(&self, what: &str, at: SystemTime, is: impl Fn(&[String]) -> bool) {
        eventually(what, || async {
            self.ours.remove_expired_at(at).await;
            is(&lines(&self.ours).await).then_some(())
        })
        .await;
    }

    /// The peer quits, and ours has noticed.
    async fn peer_quits(&self) {
        self.peer.shutdown().await;
        eventually("the peer to be gone", || async {
            let maps = self.ours.get_maps().maps;
            (maps[0].reachable_peers == 0).then_some(())
        })
        .await;
    }

    async fn shutdown(self) {
        self.ours.shutdown().await;
        self.peer.shutdown().await;
    }
}

#[tokio::test]
async fn after_launch_nothing_goes_for_ten_minutes_while_no_member_is_reached() {
    let mut two = Two::new().await;
    two.peer.shutdown().await;
    expire(&two.ours, &two.map, HOME, A).await;
    two.relaunch().await;
    let launched = SystemTime::now();

    for minute in 0..10 {
        two.ours.remove_expired_at(launched + minute * MINUTE).await;
        assert_eq!(lines(&two.ours).await.len(), 2, "after {minute} min");
    }
    two.ours.remove_expired_at(launched + 10 * MINUTE).await;

    assert_eq!(drawn(&view(&two.ours).await), [HOME]);
    two.ours.shutdown().await;
}

#[tokio::test]
async fn an_eol_report_that_arrives_in_the_first_sync_saves_the_connection() {
    let mut two = Two::new().await;
    expire(&two.peer, &two.map, A, B).await;
    expire(&two.peer, &two.map, HOME, A).await;
    let old = UtcMillis::from(SystemTime::now() - 48 * HOUR);
    two.pushed("both to have expired", |view| {
        view.connections.iter().all(|c| c.first_seen < old)
    })
    .await;
    // Our copy has both as expired when we launch.
    two.ours.shutdown().await;
    two.peer
        .report_eol(two.map.clone(), link(HOME, A), EolStage::Eol4h)
        .await
        .unwrap();
    two.relaunch().await;

    let gone = |lines: &[String]| !lines.contains(&link(A, B));
    two.checked_until("what nothing saves to go", SystemTime::now(), gone)
        .await;

    assert_eq!(lines(&two.ours).await, [link(HOME, A)]);
    two.shutdown().await;
}

#[tokio::test]
async fn after_a_sleep_it_waits_for_a_new_sync() {
    let mut two = Two::new().await;
    let started = SystemTime::now();
    two.ours.remove_expired_at(started).await;
    two.peer_quits().await;
    expire(&two.ours, &two.map, HOME, A).await;

    let woke = started + 3 * HOUR;
    two.ours.remove_expired_at(woke).await;
    two.ours.remove_expired_at(woke + MINUTE).await;
    assert_eq!(lines(&two.ours).await.len(), 2, "it synced before that");

    let dir = two.dir.path().join("peer");
    released(&dir).await;
    two.peer = open_on_network(&dir, &two.network, offline_login()).await;
    let at = woke + 2 * MINUTE;
    two.checked_until("it to go after a sync", at, |lines| lines.is_empty())
        .await;
    two.shutdown().await;
}

#[tokio::test]
async fn switched_on_during_the_wait_it_removes_nothing_until_that_is_over() {
    let mut two = Two::new().await;
    two.peer.shutdown().await;
    two.ours
        .set_remove_expired(two.map.clone(), false)
        .await
        .unwrap();
    expire(&two.ours, &two.map, HOME, A).await;
    two.relaunch().await;
    let launched = SystemTime::now();
    two.ours.remove_expired_at(launched).await;

    switch_on(&two.ours, &two.map).await;

    let waiting = view(&two.ours).await;
    assert!(waiting.remove_expired.on);
    assert_eq!(waiting.connections.len(), 2);
    for minute in 1..=10 {
        two.ours.remove_expired_at(launched + minute * MINUTE).await;
    }
    assert_eq!(drawn(&view(&two.ours).await), [HOME]);
    two.ours.shutdown().await;
}

#[tokio::test]
async fn another_member_sees_the_switch_and_what_went() {
    let two = Two::new().await;
    expire(&two.peer, &two.map, HOME, A).await;

    two.peer.remove_expired_at(SystemTime::now()).await;
    two.pushed("the removal", |view| drawn(view) == [HOME])
        .await;
    (two.peer.set_remove_expired(two.map.clone(), false))
        .await
        .unwrap();
    two.pushed("the switch", |view| !view.remove_expired.on)
        .await;

    assert_eq!(drawn(&view(&two.ours).await), [HOME], "nothing comes back");
    two.shutdown().await;
}
