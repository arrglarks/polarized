//! A picked route shows the hidden chains it goes through while the UI shows it
//! (D9 and D35 of #745), and what the undo toast then says (D24). Which chains
//! a route keeps is tested in `core`, and that they bring in no EVE-Scout
//! entries in `eve_scout_import`.

use crate::changes::settle;
use crate::common::hidden_chain::{A, AMARR, ARR, B, HOME, JITA, Setup, drawn, shows};
use crate::common::{Recorder, eventually, map_history, view};
use polarized_app::Shell;
use polarized_app::topic::{
    ActiveMapView, CharacterId, Destinations, KeptBy, KeptChain, MapView, MassState, Notice,
    OnScreen, OpenPanel, Presence, PresenceShown, RouteChoice, RouteMass, ShipShown, UiMapId,
};

/// Next to Jita, and pinned.
const PERIMETER: u32 = 30000144;
/// What shows without the hidden chain.
const OTHERS: [u32; 2] = [PERIMETER, HOME];
/// Beyond A, and on no route.
const J214534: u32 = 31000100;

/// The hidden chain, which leads from Jita to Amarr in 3 jumps.
const CHAIN: [u32; 5] = [JITA, AMARR, A, B, J214534];
const ALL: [u32; 7] = [JITA, PERIMETER, AMARR, A, B, J214534, HOME];
const SHORTCUT: [&str; 5] = ["Perimeter", "Jita", "J222914", "J105443", "Amarr"];

/// An installation with a map where Perimeter shows, and is selected. Amarr is
/// a private destination: 12 jumps by gate, or 4 through the hidden chain.
async fn set_up(setup: &Setup) -> (Shell<Recorder>, UiMapId) {
    let (shell, map) = setup.with_hidden_chain().await;
    for (a, b) in [(A, AMARR), (A, J214534)] {
        shell.connect(map.clone(), a, b).await.unwrap();
    }
    shell.pin_system(map.clone(), PERIMETER).await.unwrap();
    let selected = shell.select_system(map.clone(), Some(PERIMETER)).await;
    selected.unwrap();
    shell.add_private_destination(AMARR).await.unwrap();
    routes_are(&shell, Some(4), None).await;
    shows(&shell, "only the others", &OTHERS).await;
    (shell, map)
}

/// Waits until this is how many jumps Amarr's main and its doubtful route take.
async fn routes_are(shell: &Shell<Recorder>, main: Option<u32>, doubtful: Option<u32>) {
    eventually(&format!("{main:?} and {doubtful:?} jumps"), || async {
        let pushed = shell.sink().last::<Destinations>()?;
        let amarr = pushed.list.iter().find(|d| d.system_id == AMARR)?;
        let jumps = (amarr.main.map(|r| r.jumps), amarr.doubtful.map(|r| r.jumps));
        (jumps == (main, doubtful)).then_some(())
    })
    .await;
}

/// The UI has this on screen now.
fn on_screen(
    shell: &Shell<Recorder>,
    map: &UiMapId,
    panel: Option<OpenPanel>,
    route: Option<RouteChoice>,
) {
    let told = shell.set_on_screen(map.clone(), OnScreen { panel, route });
    told.unwrap();
}

fn connection(a: u32, b: u32) -> String {
    format!("{}:{}", a.min(b), a.max(b))
}

/// Whether the chain shows on `view`, whole, for the route alone.
fn is_kept_for_the_route(view: &MapView) -> bool {
    let kept = KeptChain {
        systems: CHAIN.to_vec(),
        by: KeptBy::Route,
    };
    drawn(view) == ALL && view.kept_chains == [kept]
}

/// How many systems the latest undo toast says are hidden, and whether they
/// hide only once the panel is closed.
fn toast(shell: &Shell<Recorder>) -> (u32, bool) {
    match shell.sink().last::<Notice>() {
        Some(Notice::Undoable {
            hidden,
            until_panel_closes,
            ..
        }) => (hidden, until_panel_closes),
        other => panic!("expected an Undoable notice, got {other:?}"),
    }
}

#[tokio::test]
async fn a_picked_route_shows_the_whole_chain_it_goes_through_while_it_is_shown() {
    let setup = Setup::new().await;
    let (shell, map) = set_up(&setup).await;
    let before = map_history(&setup.time.data());
    on_screen(&shell, &map, None, Some(RouteChoice::Main));
    assert_eq!(drawn(&view(&shell).await), OTHERS, "nothing is picked");

    shell.pick_destination(Some(AMARR)).unwrap();

    let shown = shows(&shell, "the chain", &ALL).await;
    assert!(is_kept_for_the_route(&shown), "{:?}", shown.kept_chains);
    let picked = eventually("the pick", || async {
        shell.sink().last::<Destinations>()?.picked
    })
    .await;
    let through = picked.main.unwrap().systems;
    let names: Vec<_> = through.iter().map(|s| s.system_name.as_str()).collect();
    assert_eq!(names, SHORTCUT);
    assert_eq!(
        picked.doubtful, None,
        "being hidden doesn't make it doubtful"
    );

    // The box is folded, and unfolded.
    on_screen(&shell, &map, None, None);
    shows(&shell, "the box folded", &OTHERS).await;
    on_screen(&shell, &map, None, Some(RouteChoice::Main));
    shows(&shell, "the box unfolded", &ALL).await;
    // The route is closed.
    shell.pick_destination(None).unwrap();
    shows(&shell, "the route closed", &OTHERS).await;
    assert!(
        map_history(&setup.time.data()) == before,
        "it wrote nothing"
    );
    shell.shutdown().await;
}

/// The member has no connection to check there.
#[tokio::test]
async fn a_route_that_crosses_a_hidden_chain_by_gate_alone_leaves_it_hidden() {
    /// Next to Jita too, but not to Perimeter.
    const IKUCHI: u32 = 30000138;
    let setup = Setup::new().await;
    let (shell, map) = set_up(&setup).await;
    shell.add_private_destination(IKUCHI).await.unwrap();
    on_screen(&shell, &map, None, Some(RouteChoice::Main));

    shell.pick_destination(Some(IKUCHI)).unwrap();

    let picked = eventually("the pick", || async {
        shell.sink().last::<Destinations>()?.picked
    })
    .await;
    let through = picked.main.unwrap().systems;
    let names: Vec<_> = through.iter().map(|s| s.system_name.as_str()).collect();
    assert_eq!(names, ["Perimeter", "Jita", "Ikuchi"]);
    settle(&shell).await;
    assert_eq!(drawn(&view(&shell).await), OTHERS);
    shell.shutdown().await;
}

/// The one with the doubtful connection goes through the chain, the main one by
/// gate alone.
#[tokio::test]
async fn of_two_routes_the_one_shown_counts_and_the_only_one_left_shows() {
    let setup = Setup::new().await;
    let (shell, map) = set_up(&setup).await;
    (shell.report_mass(map.clone(), connection(A, B), MassState::Critical))
        .await
        .unwrap();
    routes_are(&shell, Some(12), Some(4)).await;
    on_screen(&shell, &map, None, Some(RouteChoice::Main));
    shell.pick_destination(Some(AMARR)).unwrap();
    assert_eq!(drawn(&view(&shell).await), OTHERS);

    on_screen(&shell, &map, None, Some(RouteChoice::Doubtful));
    assert!(is_kept_for_the_route(&view(&shell).await));
    on_screen(&shell, &map, None, Some(RouteChoice::Main));
    assert_eq!(drawn(&view(&shell).await), OTHERS);

    // What was the doubtful route is the only one now, so it stays although
    // the UI still names that.
    on_screen(&shell, &map, None, Some(RouteChoice::Doubtful));
    settle(&shell).await;
    shell.sink().clear();
    shell.set_route_mass(RouteMass::Critical).await.unwrap();
    routes_are(&shell, Some(4), None).await;
    settle(&shell).await;
    assert_eq!(shell.sink().all::<ActiveMapView>(), []);
    assert!(is_kept_for_the_route(&view(&shell).await));

    // The next pick shows its main route first, whatever the UI said last.
    shell.set_route_mass(RouteMass::Reduced).await.unwrap();
    routes_are(&shell, Some(12), Some(4)).await;
    shell.pick_destination(Some(AMARR)).unwrap();
    assert_eq!(drawn(&view(&shell).await), OTHERS);
    shell.shutdown().await;
}

/// D8 and D11: the chain stays for the panel in which the member marks the
/// connection collapsed.
#[tokio::test]
async fn once_the_route_goes_another_way_the_chain_hides_unless_a_panel_is_open_in_it() {
    let setup = Setup::new().await;
    let (shell, map) = set_up(&setup).await;
    let route = Some(RouteChoice::Main);
    shell.pick_destination(Some(AMARR)).unwrap();
    on_screen(&shell, &map, None, route);
    assert!(is_kept_for_the_route(&view(&shell).await));

    let panel = Some(OpenPanel::Connection {
        connection_id: connection(A, B),
    });
    on_screen(&shell, &map, panel, route);
    let shown = view(&shell).await;
    assert_eq!(drawn(&shown), ALL);
    assert_eq!(shown.kept_chains[0].by, KeptBy::Panel);
    let collapsed = shell.mark_collapsed(map.clone(), connection(A, B)).await;
    collapsed.unwrap();
    routes_are(&shell, Some(12), None).await;
    assert_eq!(drawn(&view(&shell).await), ALL);

    on_screen(&shell, &map, None, route);
    assert_eq!(drawn(&view(&shell).await), OTHERS);

    // And without one.
    let Some(Notice::Undoable { token, .. }) = shell.sink().last::<Notice>() else {
        panic!("the report can't be undone");
    };
    shell.undo(map.clone(), token).await.unwrap();
    shows(&shell, "the way open again", &ALL).await;
    let collapsed = shell.mark_collapsed(map.clone(), connection(A, B)).await;
    collapsed.unwrap();
    shows(&shell, "the way closed", &OTHERS).await;
    shell.shutdown().await;
}

/// D24: also what the route stops showing only once it is searched again.
#[tokio::test]
async fn the_toast_counts_what_only_the_route_still_shows_or_showed() {
    let setup = Setup::new().await;
    let (shell, map) = set_up(&setup).await;
    shell.pick_destination(Some(AMARR)).unwrap();
    on_screen(&shell, &map, None, Some(RouteChoice::Main));
    shell.pin_system(map.clone(), B).await.unwrap();
    assert_eq!(view(&shell).await.kept_chains, []);

    shell.unpin_system(map.clone(), B).await.unwrap();
    assert!(is_kept_for_the_route(&view(&shell).await));
    assert_eq!(toast(&shell), (5, false));

    let removed = shell.remove_connection(map.clone(), connection(A, B)).await;
    removed.unwrap();
    assert_eq!(toast(&shell), (5, false));
    shows(&shell, "the route by gate", &OTHERS).await;
    shell.shutdown().await;
}

/// D47.
#[tokio::test]
async fn a_route_through_a_chain_that_shows_anyway_does_not_have_the_view_built_again() {
    let setup = Setup::new().await;
    let (shell, map) = set_up(&setup).await;
    shell.pin_system(map.clone(), B).await.unwrap();
    settle(&shell).await;
    shell.sink().clear();

    shell.pick_destination(Some(AMARR)).unwrap();
    for route in [Some(RouteChoice::Main), Some(RouteChoice::Doubtful), None] {
        on_screen(&shell, &map, None, route);
    }
    settle(&shell).await;

    assert_eq!(shell.sink().all::<ActiveMapView>(), []);
    shell.shutdown().await;
}

/// The pick ends with the map, so nothing is left of the route.
#[tokio::test]
async fn a_route_shown_in_one_map_keeps_nothing_once_another_was_active() {
    let setup = Setup::new().await;
    let (shell, map) = set_up(&setup).await;
    shell.pick_destination(Some(AMARR)).unwrap();
    on_screen(&shell, &map, None, Some(RouteChoice::Main));
    assert!(is_kept_for_the_route(&view(&shell).await));

    shell.create_map("Other".into()).await.unwrap();
    shell.set_active_map(map).await.unwrap();

    assert_eq!(drawn(&view(&shell).await), OTHERS);
    shell.shutdown().await;
}

/// D31 and D32. Arr's jump from HOME to Amarr is held, as Amarr is hidden. The
/// route shows it, so Arr moves there and the scan goes in. The route starts
/// there from then on, and still keeps the chain: else Arr would go back and
/// forth until the jump is settled. Its location is hidden from the map, so
/// that nothing Arr shares with peers has the scan looked at.
#[tokio::test]
async fn a_route_that_shows_where_a_held_jump_leads_lets_the_waiting_scan_in() {
    const SCAN: &str = "ABC-123\tCosmic Signature\tWormhole\tUnstable Wormhole\t100.0%\t1 AU\n";
    let setup = Setup::new().await;
    let (shell, map) = set_up(&setup).await;
    shell.connect(map.clone(), HOME, PERIMETER).await.unwrap();
    setup.time.start_log(ARR);
    setup.time.log(ARR, "J123555");
    setup.log_in(&shell, ARR, "Arr Glarks", HOME).await;
    let hidden = PresenceShown {
        location: false,
        ship: ShipShown::Hidden,
    };
    (shell.set_presence_shown(CharacterId(ARR), map.clone(), hidden))
        .await
        .unwrap();
    setup.time.log(ARR, "Amarr");
    setup.pass(&shell, 1).await;
    routes_are(&shell, Some(5), None).await;
    shell.sink().clear();
    let pasted = shell.paste_scan(map.clone(), None, SCAN.into());
    pasted.await.unwrap();
    // It is looked at once when it begins to wait.
    settle(&shell).await;
    let told = shell.sink().all::<Notice>();
    assert!(
        matches!(told[..], [Notice::PasteWaiting { .. }]),
        "{told:?}"
    );

    shell.pick_destination(Some(AMARR)).unwrap();
    on_screen(&shell, &map, None, Some(RouteChoice::Main));

    let told = eventually("the scan to go in", || async {
        let told = shell.sink().all::<Notice>();
        (told.len() > 1).then_some(told)
    })
    .await;
    assert!(
        matches!(told[1], Notice::PasteAccepted { system_id, .. } if system_id == AMARR),
        "{told:?}"
    );
    eventually("routes to start in Amarr", || async {
        let start = shell.sink().last::<Destinations>()?.start?;
        (start.system_id == AMARR).then_some(())
    })
    .await;
    settle(&shell).await;
    shell.sink().clear();
    settle(&shell).await;
    assert_eq!(shell.sink().all::<ActiveMapView>(), []);
    assert_eq!(shell.sink().all::<Presence>(), []);
    assert!(drawn(&view(&shell).await).contains(&AMARR));
    shell.shutdown().await;
}
