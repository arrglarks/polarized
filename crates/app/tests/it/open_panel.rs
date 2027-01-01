//! An open panel keeps its chain on this member's view until it is closed (D8
//! of #745), and what the undo toast then says (D24). Which chain a panel
//! keeps is tested in `core`, and a peer that cuts off the selected system in
//! `peer_removes_selected`.

use std::time::{Duration, SystemTime};

use crate::changes::settle;
use crate::common::hidden_chain::{A, AMARR, ARR, B, HOME, JITA, Setup, drawn, hides_at};
use crate::common::{Recorder, view};
use polarized_app::Shell;
use polarized_app::topic::{
    ActiveMapView, ConnectionPick, KeptBy, KeptChain, LeadsTo, MapView, Notice, OnScreen,
    OpenPanel, ScanGroup, SignatureGroup, UiMapId, UndoAction,
};

/// The chain A – B – JITA shows, and so does HOME.
const ALL: [u32; 4] = [JITA, A, B, HOME];

fn system(system_id: u32) -> Option<OpenPanel> {
    Some(OpenPanel::System { system_id })
}

fn connection(a: u32, b: u32) -> Option<OpenPanel> {
    let connection_id = format!("{}:{}", a.min(b), a.max(b));
    Some(OpenPanel::Connection { connection_id })
}

/// The UI says which panel is open now.
fn open(shell: &Shell<Recorder>, map: &UiMapId, panel: Option<OpenPanel>) {
    let told = shell.set_on_screen(map.clone(), OnScreen { panel, route: None });
    told.unwrap();
}

async fn remove(shell: &Shell<Recorder>, map: &UiMapId, a: u32, b: u32) {
    let connection = format!("{}:{}", a.min(b), a.max(b));
    let removed = shell.remove_connection(map.clone(), connection);
    removed.await.unwrap();
}

/// What `view` draws, and whether `systems` are what only a panel keeps.
fn kept_by_panel(view: &MapView, systems: &[u32]) -> bool {
    let kept = KeptChain {
        systems: systems.to_vec(),
        by: KeptBy::Panel,
    };
    view.kept_chains == [kept]
}

/// The latest undo toast: its token, how many systems it says are hidden, and
/// whether it says that they hide once the panel is closed.
fn toast(shell: &Shell<Recorder>) -> (u32, u32, bool) {
    match shell.sink().last::<Notice>() {
        Some(Notice::Undoable {
            token,
            hidden,
            until_panel_closes,
            ..
        }) => (token, hidden, until_panel_closes),
        other => panic!("expected an Undoable notice, got {other:?}"),
    }
}

#[tokio::test]
async fn a_chain_that_loses_its_last_pin_or_home_stays_until_the_panel_in_it_closes() {
    let setup = Setup::new().await;
    let (shell, map) = setup.with_hidden_chain().await;
    // Of the selected system, one that an edit holds after the selection has
    // moved on, and a connection's.
    let panels = [
        (Some(A), system(A)),
        (Some(HOME), system(A)),
        (Some(HOME), connection(A, B)),
    ];
    for (selected, panel) in panels {
        for is_home in [false, true] {
            if is_home {
                shell.add_home(map.clone(), JITA).await.unwrap();
            } else {
                shell.pin_system(map.clone(), JITA).await.unwrap();
            }
            shell.select_system(map.clone(), selected).await.unwrap();
            open(&shell, &map, panel.clone());
            assert_eq!(view(&shell).await.kept_chains, []);

            if is_home {
                shell.remove_home(map.clone(), JITA).await.unwrap();
            } else {
                shell.unpin_system(map.clone(), JITA).await.unwrap();
            }

            let shown = view(&shell).await;
            assert_eq!(drawn(&shown), ALL, "{panel:?}");
            assert!(kept_by_panel(&shown, &[JITA, A, B]), "{panel:?}");
            assert_eq!(shown.selected, selected);
            let (token, hidden, until_panel_closes) = toast(&shell);
            assert_eq!((hidden, until_panel_closes), (3, true));

            open(&shell, &map, None);
            assert_eq!(drawn(&view(&shell).await), [HOME], "{panel:?}");
            // D25: no second toast.
            assert_eq!(toast(&shell).0, token);

            shell.undo(map.clone(), token).await.unwrap();
            assert_eq!(drawn(&view(&shell).await), ALL, "undone");
            if is_home {
                shell.remove_home(map.clone(), JITA).await.unwrap();
            } else {
                shell.unpin_system(map.clone(), JITA).await.unwrap();
            }
        }
    }
    shell.shutdown().await;
}

#[tokio::test]
async fn a_removed_connection_leaves_what_a_panel_is_open_in_but_keeps_nothing_by_its_own() {
    let setup = Setup::new().await;
    let (shell, map) = setup.with_hidden_chain().await;

    for panel in [system(B), connection(A, B)] {
        shell.connect(map.clone(), HOME, B).await.unwrap();
        open(&shell, &map, panel);
        remove(&shell, &map, HOME, B).await;
        let shown = view(&shell).await;
        assert_eq!(drawn(&shown), ALL);
        assert!(kept_by_panel(&shown, &[JITA, A, B]));
        let (_, hidden, until_panel_closes) = toast(&shell);
        assert_eq!((hidden, until_panel_closes), (3, true));
        open(&shell, &map, None);
    }

    shell.connect(map.clone(), HOME, B).await.unwrap();
    open(&shell, &map, connection(HOME, B));
    remove(&shell, &map, HOME, B).await;
    assert_eq!(drawn(&view(&shell).await), [HOME]);
    let (_, hidden, until_panel_closes) = toast(&shell);
    assert_eq!((hidden, until_panel_closes), (3, false));
    shell.shutdown().await;
}

/// D24.
#[tokio::test]
async fn the_toast_says_now_hidden_if_the_panel_keeps_only_some_of_the_systems() {
    let setup = Setup::new().await;
    let (shell, map) = setup.with_hidden_chain().await;
    let wormhole = (ScanGroup::Signature, SignatureGroup::Wormhole);
    let holes = [("ABC-123", B), ("DEF-456", AMARR)];
    for (sig_id, target) in holes {
        (shell.add_signature(
            map.clone(),
            HOME,
            sig_id.into(),
            wormhole.0,
            wormhole.1,
            None,
        ))
        .await
        .unwrap();
        let led = shell.lead_to(
            map.clone(),
            HOME,
            sig_id.into(),
            target,
            ConnectionPick::Decide,
        );
        assert_eq!(led.await.unwrap(), LeadsTo::Done);
    }
    open(&shell, &map, system(AMARR));

    let missing = holes.map(|(sig_id, _)| sig_id.to_string()).to_vec();
    (shell.remove_signatures(map.clone(), HOME, missing))
        .await
        .unwrap();

    let shown = view(&shell).await;
    assert_eq!(drawn(&shown), [AMARR, HOME]);
    assert!(kept_by_panel(&shown, &[AMARR]));
    let (_, hidden, until_panel_closes) = toast(&shell);
    assert_eq!((hidden, until_panel_closes), (4, false));
    shell.shutdown().await;
}

/// D24: the toast has named the only one.
#[tokio::test]
async fn a_system_without_connections_stays_as_well_and_is_only_named() {
    let setup = Setup::new().await;
    let (shell, map) = setup.with_hidden_chain().await;
    shell.pin_system(map.clone(), AMARR).await.unwrap();
    open(&shell, &map, system(AMARR));

    shell.unpin_system(map.clone(), AMARR).await.unwrap();

    let shown = view(&shell).await;
    assert!(kept_by_panel(&shown, &[AMARR]));
    let told = shell.sink().last::<Notice>().unwrap();
    let Notice::Undoable {
        action,
        hidden: 0,
        until_panel_closes: false,
        ..
    } = told
    else {
        panic!("{told:?}");
    };
    let unpinned = UndoAction::Unpinned {
        system: "Amarr".into(),
        only_while_online: false,
    };
    assert_eq!(action, unpinned);
    shell.shutdown().await;
}

#[tokio::test]
async fn a_panel_left_open_keeps_its_chain_while_another_map_is_active() {
    let setup = Setup::new().await;
    let (shell, map) = setup.with_hidden_chain().await;
    shell.pin_system(map.clone(), JITA).await.unwrap();
    open(&shell, &map, connection(A, B));
    let other = shell.create_map("Other".into()).await.unwrap();
    open(&shell, &other, None);

    shell.unpin_system(map.clone(), JITA).await.unwrap();
    shell.set_active_map(map.clone()).await.unwrap();

    let shown = view(&shell).await;
    assert_eq!(drawn(&shown), ALL);
    assert!(kept_by_panel(&shown, &[JITA, A, B]));
    open(&shell, &map, None);
    assert_eq!(drawn(&view(&shell).await), [HOME]);
    shell.shutdown().await;
}

/// D7 and D8: the wait runs on under the panel.
#[tokio::test]
async fn once_the_panel_closes_the_chain_stays_for_what_is_left_of_the_wait() {
    let setup = Setup::new().await;
    let (shell, map) = setup.with_hidden_chain().await;
    setup.log_in(&shell, ARR, "Arr Glarks", A).await;
    open(&shell, &map, system(A));

    setup.log_off(&shell, ARR).await;
    assert!(kept_by_panel(&view(&shell).await, &[JITA, A, B]));
    open(&shell, &map, None);
    let shown = view(&shell).await;
    assert_eq!(drawn(&shown), ALL);
    let hides_at = hides_at(&shown).expect("it waits");

    open(&shell, &map, system(A));
    let since_1970 = Duration::from_millis(hides_at.0.try_into().unwrap());
    shell.end_waits_at(SystemTime::UNIX_EPOCH + since_1970);
    assert!(kept_by_panel(&view(&shell).await, &[JITA, A, B]));
    open(&shell, &map, None);
    assert_eq!(drawn(&view(&shell).await), [HOME]);
    shell.shutdown().await;
}

/// The connection that takes its place has another ID, which the UI hears of
/// only afterwards (#397).
#[tokio::test]
async fn switching_a_founding_signature_in_its_panel_keeps_the_chain() {
    let setup = Setup::new().await;
    let (shell, map) = setup.with_hidden_chain().await;
    let wormhole = (ScanGroup::Signature, SignatureGroup::Wormhole);
    shell.pin_system(map.clone(), JITA).await.unwrap();
    for sig_id in ["ABC-123", "DEF-456"] {
        let added =
            shell.add_signature(map.clone(), A, sig_id.into(), wormhole.0, wormhole.1, None);
        added.await.unwrap();
    }
    let led = shell.lead_to(
        map.clone(),
        A,
        "ABC-123".into(),
        AMARR,
        ConnectionPick::Decide,
    );
    assert_eq!(led.await.unwrap(), LeadsTo::Done);
    let founded = format!("{AMARR}:{A}@{A}/ABC-123");
    let panel = OpenPanel::Connection {
        connection_id: founded.clone(),
    };
    open(&shell, &map, Some(panel));
    shell.unpin_system(map.clone(), JITA).await.unwrap();
    let chain = [JITA, AMARR, A, B];
    assert!(kept_by_panel(&view(&shell).await, &chain));

    let switched = shell.claim_signature(map.clone(), founded, A, Some("DEF-456".into()));
    let now = switched.await.unwrap();

    assert_eq!(now, Some(format!("{AMARR}:{A}@{A}/DEF-456")));
    assert!(kept_by_panel(&view(&shell).await, &chain));
    let (_, hidden, _) = toast(&shell);
    assert_eq!(hidden, 0);
    shell.shutdown().await;
}

/// A Connection panel opened in another chain takes the place of the System
/// panel, whose chain hides then. The panel doesn't come back with it (#297).
#[tokio::test]
async fn a_panel_that_gives_way_to_one_elsewhere_lets_its_chain_go_with_the_selection() {
    let setup = Setup::new().await;
    let (shell, map) = setup.with_hidden_chain().await;
    shell.connect(map.clone(), HOME, AMARR).await.unwrap();
    shell.pin_system(map.clone(), JITA).await.unwrap();
    shell.select_system(map.clone(), Some(A)).await.unwrap();
    open(&shell, &map, system(A));
    shell.unpin_system(map.clone(), JITA).await.unwrap();

    open(&shell, &map, connection(HOME, AMARR));

    assert_eq!(drawn(&view(&shell).await), [AMARR, HOME]);
    shell.pin_system(map, JITA).await.unwrap();
    assert_eq!(view(&shell).await.selected, None);
    shell.shutdown().await;
}

/// D47.
#[tokio::test]
async fn a_panel_in_a_chain_that_shows_anyway_does_not_have_the_view_built_again() {
    let setup = Setup::new().await;
    let (shell, map) = setup.with_hidden_chain().await;
    shell.pin_system(map.clone(), JITA).await.unwrap();
    settle(&shell).await;
    shell.sink().clear();

    for panel in [system(A), connection(A, B), system(HOME), None] {
        open(&shell, &map, panel);
    }
    settle(&shell).await;

    assert_eq!(shell.sink().all::<ActiveMapView>(), []);
    shell.shutdown().await;
}
