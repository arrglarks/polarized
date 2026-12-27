//! Map-wide destinations (D2 to D8, T7): in the map, for every member,
//! edited by whoever may edit its homes. What concurrent edits come to is
//! tested in `core`.

use super::gated::Gated;
use super::*;
use crate::log_privacy::map_history;
use polarized_app::topic::{ActiveMapView, Notice, UndoAction};
use polarized_app::{CommandError, ErrorKind};

/// A system that static data doesn't have.
const UNKNOWN: u32 = 39_999_999;

/// The names of the lines that are map-wide.
fn map_wide(destinations: &Destinations) -> Vec<&str> {
    let list = destinations.list.iter().filter(|line| line.map_wide);
    list.map(|line| line.system_name.as_str()).collect()
}

/// The undo toasts so far for map-wide destinations, each by its token and
/// the system it names.
fn undoables(shell: &Shell<Recorder>) -> Vec<(u32, String)> {
    let notices = shell.sink().all::<Notice>().into_iter();
    notices
        .filter_map(|notice| match notice {
            Notice::Undoable {
                token,
                action: UndoAction::RemovedMapDestination { system },
                ..
            } => Some((token, system)),
            _ => None,
        })
        .collect()
}

/// Fails the test unless `outcome` is a refusal with this `reason`.
fn assert_refused(outcome: Result<(), CommandError>, reason: &str) {
    let refused = outcome.unwrap_err();
    assert_eq!(refused.kind, ErrorKind::InvalidArgument);
    assert_eq!(refused.message, reason);
}

const NOT_PERMITTED: &str =
    "only the map's owner or a manager can change its map-wide destinations";

// 44
#[tokio::test]
async fn adding_and_removing_one_pushes_the_list_and_leaves_the_map_view() {
    let world = World::new().await;
    let shell = world.open("a").await;
    let map = map(&shell, "Chain", &[JITA]).await;
    shell.select_system(map.clone(), Some(JITA)).await.unwrap();
    pushed(&shell, "the start", |d| d.start.is_some()).await;
    eventually("the selection in the view", || async {
        let view = shell.sink().last::<ActiveMapView>()?.map?;
        view.selected
    })
    .await;
    shell.sink().clear();

    (shell.add_map_destination(map.clone(), NEW_CALDARI))
        .await
        .unwrap();
    let expected = [("Jita", Some(0), None), ("New Caldari", Some(1), None)];
    let shown = pushed(&shell, "the route to it", |d| lines(d) == expected).await;
    assert_eq!(map_wide(&shown), ["New Caldari"]);
    assert!(!shown.list[1].on_map);
    (shell.remove_map_destination(map.clone(), NEW_CALDARI, true))
        .await
        .unwrap();
    pushed(&shell, "the line gone", |d| d.list.len() == 1).await;

    // The view after them is the next edit's.
    let label = Some("Trade".to_owned());
    (shell.set_label(map, JITA, label.clone())).await.unwrap();
    eventually("the label in the view", || async {
        let view = shell.sink().last::<ActiveMapView>()?.map?;
        (view.systems[0].label == label).then_some(())
    })
    .await;
    assert_eq!(shell.sink().all::<ActiveMapView>().len(), 1);
    shell.shutdown().await;
}

// 35, and D6 with signed homes.
#[tokio::test]
async fn in_a_gated_map_only_the_owner_and_managers_edit_them() {
    let world = World::new().await;
    let gated = Gated::new(&world).await;
    let Gated { a, b, map } = &gated;
    let shows = async |may_edit: bool, systems: &[&str]| {
        let what = format!("{systems:?}, which B may edit: {may_edit}");
        pushed(b, &what, |d| {
            d.may_edit_map_wide == may_edit && map_wide(d) == systems
        })
        .await;
    };
    a.add_map_destination(map.clone(), AMARR).await.unwrap();
    shows(false, &["Amarr"]).await;
    let refused = a.add_map_destination(map.clone(), PERIMETER).await;
    assert_refused(
        refused,
        "the map's homes are destinations for everyone already",
    );

    let refused = b.add_map_destination(map.clone(), JITA).await;
    assert_refused(refused, NOT_PERMITTED);
    let refused = b.remove_map_destination(map.clone(), AMARR, true).await;
    assert_refused(refused, NOT_PERMITTED);

    let bee = gated.make_b_a_manager().await;
    shows(true, &["Amarr"]).await;
    b.add_map_destination(map.clone(), JITA).await.unwrap();
    pushed(a, "the manager's too", |d| map_wide(d) == ["Amarr", "Jita"]).await;
    (b.remove_map_destination(map.clone(), AMARR, true))
        .await
        .unwrap();
    pushed(a, "the manager's alone", |d| map_wide(d) == ["Jita"]).await;

    a.remove_manager(map.clone(), bee).await.unwrap();
    shows(false, &["Jita"]).await;
    let refused = b.remove_map_destination(map.clone(), JITA, true).await;
    assert_refused(refused, NOT_PERMITTED);

    // 50: the undo of what B removed as a manager needs the right too.
    let toasts = undoables(b);
    let [(token, system)] = toasts.as_slice() else {
        panic!("expected one undo toast, got {toasts:?}");
    };
    assert_eq!(system, "Amarr");
    assert_refused(b.undo(map.clone(), *token).await, NOT_PERMITTED);

    // Whatever B had written would have come before this.
    b.pin_system(map.clone(), MAURASI).await.unwrap();
    eventually("B's pin in A's view", || async {
        let view = a.sink().last::<ActiveMapView>()?.map?;
        view.systems.iter().find(|s| s.id == MAURASI).map(|_| ())
    })
    .await;
    assert_eq!(map_wide(&a.get_destinations()), ["Jita"]);
    gated.shutdown().await;
}

// 36
#[tokio::test]
async fn one_that_a_peer_wrote_without_the_right_is_listed() {
    let world = World::new().await;
    let gated = Gated::new(&world).await;
    let Gated { a, b, map } = &gated;
    pushed(b, "the home", |d| d.list.len() == 1).await;
    assert!(!b.get_destinations().may_edit_map_wide);

    b.write_map_destinations(map, vec![AMARR]).await;

    pushed(a, "B's entry", |d| map_wide(d) == ["Amarr"]).await;
    // One edit of the owner's puts it right.
    (a.remove_map_destination(map.clone(), AMARR, true))
        .await
        .unwrap();
    pushed(b, "the home alone", |d| map_wide(d).is_empty()).await;
    gated.shutdown().await;
}

// D6
#[tokio::test]
async fn a_home_with_an_entry_shows_as_a_home_only_and_cannot_be_added() {
    let world = World::new().await;
    let shell = world.open("a").await;
    let map = map(&shell, "Chain", &[JITA]).await;
    let refused = shell.add_map_destination(map.clone(), JITA).await;
    assert_refused(
        refused,
        "the map's homes are destinations for everyone already",
    );

    shell.write_map_destinations(&map, vec![JITA, AMARR]).await;

    let shown = pushed(&shell, "both lines", |d| d.list.len() == 2).await;
    assert_eq!(map_wide(&shown), ["Amarr"]);
    shell.shutdown().await;
}

/// Makes Amarr map-wide in `shell`'s map `map`, then a home, and then no home
/// any more, twice: the second time it is given an entry while it is a home.
/// It is private throughout (D7), so its line stays. No push may show it as a
/// home and map-wide, or as neither before it stops being a home.
async fn becomes_a_home_and_stops_being_one(shell: &Shell<Recorder>, map: &UiMapId) {
    let sorts = |d: &Destinations| {
        let amarr = d.list.iter().find(|line| line.system_id == AMARR);
        amarr.map(|line| (line.home, line.map_wide, line.private))
    };
    const MAP_WIDE: (bool, bool, bool) = (false, true, true);
    const HOME: (bool, bool, bool) = (true, false, true);
    const PRIVATE: (bool, bool, bool) = (false, false, true);
    let shows = async |expected| {
        pushed(shell, &format!("{expected:?}"), |d| {
            sorts(d) == Some(expected)
        })
        .await;
    };
    shell.add_private_destination(AMARR).await.unwrap();
    shows(PRIVATE).await;
    shell.sink().clear();

    shell.add_map_destination(map.clone(), AMARR).await.unwrap();
    shows(MAP_WIDE).await;
    shell.add_home(map.clone(), AMARR).await.unwrap();
    shows(HOME).await;
    shell.remove_home(map.clone(), AMARR).await.unwrap();
    shows(PRIVATE).await;
    shell.add_home(map.clone(), AMARR).await.unwrap();
    shows(HOME).await;
    // Another member's, written while this one made it a home.
    shell.write_map_destinations(map, vec![AMARR]).await;
    shell.remove_home(map.clone(), AMARR).await.unwrap();
    shows(PRIVATE).await;

    let mut seen: Vec<_> = shell
        .sink()
        .all::<Destinations>()
        .iter()
        .map(sorts)
        .collect();
    seen.dedup();
    let expected = [MAP_WIDE, HOME, PRIVATE, HOME, PRIVATE];
    assert_eq!(seen, expected.map(Some));
    assert_eq!(shell.get_destinations().list.len(), 2);
}

// 34, without signed homes.
#[tokio::test]
async fn one_that_becomes_a_home_and_stops_being_one_is_off_the_list() {
    let world = World::new().await;
    let shell = world.open("a").await;
    let map = map(&shell, "Chain", &[JITA]).await;
    becomes_a_home_and_stops_being_one(&shell, &map).await;
    shell.shutdown().await;
}

// 34, with signed homes.
#[tokio::test]
async fn one_that_becomes_a_signed_home_and_stops_being_one_is_off_the_list() {
    let world = World::new().await;
    let gated = Gated::new(&world).await;
    let Gated { a, b, map } = &gated;
    pushed(a, "the home", |d| d.list.len() == 1).await;
    becomes_a_home_and_stops_being_one(a, map).await;
    pushed(b, "the home alone", |d| {
        d.list.len() == 1 && d.list[0].home && map_wide(d).is_empty()
    })
    .await;
    gated.shutdown().await;
}

// The signed list and the document reach the shell apart.
#[tokio::test]
async fn a_signed_home_and_its_entry_go_in_one_push_whatever_else_is_signed() {
    let world = World::new().await;
    let gated = Gated::new(&world).await;
    let Gated { a, map, .. } = &gated;
    let mut bee = gated.make_b_a_manager().await;
    for _ in 0..5 {
        a.add_home(map.clone(), AMARR).await.unwrap();
        a.write_map_destinations(map, vec![AMARR]).await;
        pushed(a, "Amarr as a home", |d| d.list.len() == 2).await;
        a.sink().clear();

        // The news of the managers can have the shell read the homes before
        // it hears that the document changed.
        let (managers, home) = tokio::join!(
            a.remove_manager(map.clone(), bee),
            a.remove_home(map.clone(), AMARR),
        );
        managers.unwrap();
        home.unwrap();

        pushed(a, "Perimeter alone", |d| d.list.len() == 1).await;
        for push in a.sink().all::<Destinations>() {
            assert_eq!(map_wide(&push), [""; 0]);
        }
        bee = gated.make_b_a_manager().await;
    }
    gated.shutdown().await;
}

// 37, and D5: what this version doesn't know isn't shown, but counts.
#[tokio::test]
async fn past_a_hundred_an_add_is_refused_and_those_of_two_members_at_once_all_show() {
    const FULL: &str = "a map can have at most 100 map-wide destinations; remove one first";
    let world = World::new().await;
    let a = world.open("a").await;
    let map = map(&a, "Chain", &[]).await;
    // Tanoo and the 97 systems after it.
    let known = 30_000_001..=30_000_098;
    a.write_map_destinations(&map, known.chain([UNKNOWN]).collect())
        .await;
    let b = world.open("b").await;
    b.join_map(invite(&a, &map).await).await.unwrap();
    pushed(&b, "A's destinations", |d| map_wide(d).len() == 98).await;

    // Each adds the hundredth while the other is away.
    a.shutdown().await;
    drop(a);
    b.add_map_destination(map.clone(), AMARR).await.unwrap();
    assert_refused(b.add_map_destination(map.clone(), TAMA).await, FULL);
    // One that is listed is no more than there were.
    b.add_map_destination(map.clone(), AMARR).await.unwrap();
    b.shutdown().await;
    drop(b);
    let a = world.open("a").await;
    a.add_map_destination(map.clone(), JITA).await.unwrap();
    let b = world.open("b").await;

    for shell in [&a, &b] {
        eventually("all of them", || async {
            let listed = shell.get_destinations();
            let listed = map_wide(&listed);
            let both = listed.contains(&"Amarr") && listed.contains(&"Jita");
            (both && listed.len() == 100).then_some(())
        })
        .await;
        assert_refused(shell.add_map_destination(map.clone(), TAMA).await, FULL);
    }
    // 101, then 100: still full. The undo isn't held to the limit.
    (a.remove_map_destination(map.clone(), JITA, true))
        .await
        .unwrap();
    assert_refused(a.add_map_destination(map.clone(), TAMA).await, FULL);
    let (token, _) = undoables(&a)[0].clone();
    a.undo(map, token).await.unwrap();
    pushed(&a, "Jita back", |d| map_wide(d).contains(&"Jita")).await;
    a.shutdown().await;
    b.shutdown().await;
}

// 38
#[tokio::test]
async fn each_map_has_its_own_which_stay_over_a_restart_and_go_with_the_map() {
    let world = World::new().await;
    let shell = world.open("a").await;
    let first = map(&shell, "First", &[JITA]).await;
    shell.add_map_destination(first, AMARR).await.unwrap();
    let second = map(&shell, "Second", &[JITA]).await;
    (shell.add_map_destination(second.clone(), TAMA))
        .await
        .unwrap();
    pushed(&shell, "the second map's", |d| map_wide(d) == ["Tama"]).await;
    shell.shutdown().await;
    drop(shell);

    let shell = world.open("a").await;
    assert_eq!(map_wide(&shell.get_destinations()), ["Tama"]);
    shell.leave_map(second).await.unwrap();
    assert_eq!(map_wide(&shell.get_destinations()), ["Amarr"]);
    shell.shutdown().await;
}

// 49
#[tokio::test]
async fn one_that_is_private_too_is_one_line_and_each_comes_off_by_itself() {
    let world = World::new().await;
    let shell = world.open("a").await;
    let map = map(&shell, "Chain", &[]).await;
    let sorts = |d: &Destinations| -> Vec<(bool, bool)> {
        let list = d.list.iter();
        list.map(|line| (line.map_wide, line.private)).collect()
    };
    let shows = async |expected: &[(bool, bool)]| {
        pushed(&shell, &format!("{expected:?}"), |d| sorts(d) == expected).await;
    };
    let add = async || shell.add_map_destination(map.clone(), AMARR).await;
    let remove = async || {
        let removed = shell.remove_map_destination(map.clone(), AMARR, true);
        removed.await.unwrap();
    };
    add().await.unwrap();
    shell.add_private_destination(AMARR).await.unwrap();
    shows(&[(true, true)]).await;

    // Its line stays both times.
    remove().await;
    shows(&[(false, true)]).await;
    add().await.unwrap();
    shows(&[(true, true)]).await;
    shell.remove_private_destination(AMARR, true).await.unwrap();
    shows(&[(true, false)]).await;
    let toasts = || shell.sink().all::<Notice>();
    assert_eq!(toasts(), []);

    remove().await;
    shows(&[]).await;
    let (token, system) = undoables(&shell)[0].clone();
    assert_eq!(system, "Amarr");
    shell.undo(map.clone(), token).await.unwrap();
    shows(&[(true, false)]).await;

    // Removing one that isn't listed takes no line away.
    (shell.remove_map_destination(map.clone(), TAMA, true))
        .await
        .unwrap();
    assert_eq!(toasts().len(), 1);
    shell.shutdown().await;
}

// 50
#[tokio::test]
async fn an_undo_writes_nothing_once_it_is_listed_again_or_a_home() {
    let world = World::new().await;
    let shell = world.open("a").await;
    let map = map(&shell, "Chain", &[]).await;
    for (i, home) in [false, true].into_iter().enumerate() {
        (shell.add_map_destination(map.clone(), AMARR))
            .await
            .unwrap();
        (shell.remove_map_destination(map.clone(), AMARR, true))
            .await
            .unwrap();
        let (token, _) = undoables(&shell)[i].clone();
        let listed_since = if home {
            shell.add_home(map.clone(), AMARR).await
        } else {
            shell.add_map_destination(map.clone(), AMARR).await
        };
        listed_since.unwrap();
        let before = map_history(&world.dir("a"));

        shell.undo(map.clone(), token).await.unwrap();

        assert!(map_history(&world.dir("a")) == before, "a home: {home}");
    }
    shell.shutdown().await;
}
