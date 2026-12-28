//! Private destinations (D7): this installation's own, on every map and
//! never in one.

use std::future::{Future, poll_fn};
use std::pin::pin;
use std::task::Poll;

use super::*;
use crate::common::kill_world::files;
use crate::common::map_history;
use crate::log_privacy::Tapped;
use polarized_app::ErrorKind;

/// The names of the lines that are private.
fn private(destinations: &Destinations) -> Vec<&str> {
    let list = destinations.list.iter().filter(|line| line.private);
    list.map(|line| line.system_name.as_str()).collect()
}

/// What the undo toast says of a private destination.
fn removed(system: &str) -> UndoAction {
    let system = system.into();
    UndoAction::RemovedPrivateDestination { system }
}

/// Has installation `name`, not opened yet, keep these private destinations.
fn keep_private(world: &World, name: &str, systems: impl IntoIterator<Item = u32>) {
    let systems: Vec<String> = systems.into_iter().map(|s| s.to_string()).collect();
    let settings = format!(r#"{{ "private_destinations": [{}] }}"#, systems.join(", "));
    let record = format!(r#"{{ "format_version": 1, "settings": {settings} }}"#);
    std::fs::create_dir_all(world.dir(name)).unwrap();
    std::fs::write(world.dir(name).join("installation.json"), record).unwrap();
}

// 32
#[tokio::test]
async fn a_new_map_lists_its_homes_and_the_private_destinations_from_before() {
    let world = World::new().await;
    let shell = world.open("a").await;
    shell.add_private_destination(AMARR).await.unwrap();

    let map = shell.create_map("Chain".into()).await.unwrap();
    shell.add_home(map, JITA).await.unwrap();

    let shown = pushed(&shell, "both", |d| d.list.len() == 2).await;
    let sorts: Vec<_> = (shown.list.iter())
        .map(|line| (line.system_name.as_str(), line.home, line.private))
        .collect();
    assert_eq!(sorts, [("Amarr", false, true), ("Jita", true, false)]);
    shell.shutdown().await;
}

// 33
#[tokio::test]
async fn a_home_that_is_private_too_has_one_line_and_stays_when_it_is_no_home() {
    let world = World::new().await;
    let shell = world.open("a").await;
    // A map keeps its last home.
    let map = map(&shell, "Chain", &[AMARR, JITA]).await;

    shell.add_private_destination(JITA).await.unwrap();
    let shown = pushed(&shell, "the private mark", |d| private(d) == ["Jita"]).await;
    assert_eq!(lines(&shown).len(), 2);
    assert!(shown.list.iter().all(|line| line.home));

    shell.remove_home(map, JITA).await.unwrap();
    let homes = |d: &Destinations| d.list.iter().filter(|line| line.home).count();
    let shown = pushed(&shell, "one home less", |d| homes(d) == 1).await;
    assert_eq!(private(&shown), ["Jita"]);
    shell.shutdown().await;
}

#[tokio::test]
async fn adding_and_removing_one_leaves_the_map_as_it_is() {
    let world = World::new().await;
    let shell = world.open("a").await;
    let shown = pushes_only_the_list(
        &shell,
        async |_| shell.add_private_destination(NEW_CALDARI).await.unwrap(),
        async |_| {
            let removed = shell.remove_private_destination(NEW_CALDARI, true);
            removed.await.unwrap();
        },
    )
    .await;
    assert_eq!(private(&shown), ["New Caldari"]);
    shell.shutdown().await;
}

// 37, and D5: what this version doesn't know isn't shown, but counts.
#[tokio::test]
async fn past_a_hundred_an_add_is_refused_with_the_reason() {
    let world = World::new().await;
    // Tanoo and the 98 systems after it.
    keep_private(&world, "a", (30_000_001..=30_000_099).chain([UNKNOWN]));
    let shell = world.open("a").await;
    map(&shell, "Chain", &[]).await;
    assert_eq!(shell.get_destinations().list.len(), 99);

    let refused = shell.add_private_destination(AMARR).await.unwrap_err();
    assert_eq!(refused.kind, ErrorKind::InvalidArgument);
    assert_eq!(
        refused.message,
        "you can have at most 100 private destinations; remove one first"
    );
    assert_eq!(shell.get_destinations().list.len(), 99);
    // One that is listed is no more than there were.
    shell.add_private_destination(30_000_001).await.unwrap();

    shell
        .remove_private_destination(30_000_001, true)
        .await
        .unwrap();
    shell.add_private_destination(AMARR).await.unwrap();
    // The undo isn't held to the limit.
    let token = only_undoable(&shell, &removed("Tanoo"));
    let map = shell.get_destinations().map_id.unwrap();
    shell.undo(map, token).await.unwrap();
    let shown = pushed(&shell, "one too many", |d| d.list.len() == 100).await;
    assert!(private(&shown).contains(&"Tanoo"));
    assert!(private(&shown).contains(&"Amarr"));
    shell.shutdown().await;
}

#[tokio::test]
async fn a_system_that_doesnt_exist_is_refused() {
    let world = World::new().await;
    let shell = world.open("a").await;
    let refused = shell.add_private_destination(1).await.unwrap_err();
    assert_eq!(refused.kind, ErrorKind::InvalidArgument);
    shell.shutdown().await;
}

// 38
#[tokio::test]
async fn they_stay_over_a_restart_on_another_map_and_after_leaving_one() {
    let world = World::new().await;
    let shell = world.open("a").await;
    let first = map(&shell, "First", &[JITA]).await;
    shell.add_private_destination(AMARR).await.unwrap();
    shell.add_private_destination(TAMA).await.unwrap();
    shell.remove_private_destination(TAMA, true).await.unwrap();
    shell.shutdown().await;
    drop(shell);

    let shell = world.open("a").await;
    assert_eq!(private(&shell.get_destinations()), ["Amarr"]);
    let second = shell.create_map("Second".into()).await.unwrap();
    let on_second = |d: &Destinations| d.map_id.as_ref() == Some(&second);
    let shown = pushed(&shell, "the second map", on_second).await;
    assert_eq!(lines(&shown), [("Amarr", None, None)]);

    shell.leave_map(first).await.unwrap();
    assert_eq!(private(&shell.get_destinations()), ["Amarr"]);
    shell.shutdown().await;
}

/// A new map is read before it is shown, so the list is never empty meanwhile
/// (#638).
#[tokio::test]
async fn they_are_on_the_list_of_a_new_map_from_the_first_push() {
    let world = World::new().await;
    let shell = world.open("a").await;
    map(&shell, "First", &[]).await;
    shell.add_private_destination(AMARR).await.unwrap();
    for name in ["Second", "Third", "Fourth", "Fifth"] {
        let new = shell.create_map(name.into()).await.unwrap();
        let of_new = |d: &Destinations| d.map_id.as_ref() == Some(&new);
        pushed(&shell, "the new map", of_new).await;
        let pushes = shell.sink().all::<Destinations>();
        let first = pushes.iter().find(|d| of_new(d)).unwrap();
        assert_eq!(private(first), ["Amarr"], "{name}");
    }
    shell.shutdown().await;
}

// 39
#[tokio::test]
async fn nothing_of_them_goes_into_the_map_or_to_a_peer() {
    let world = World::new().await;
    let sent = Tapped::new(&world.network);
    let a = world.open_through("a", sent.clone()).await;
    let b = world.open("b").await;
    let map = map(&a, "Chain", &[JITA]).await;
    a.add_private_destination(AMARR).await.unwrap();
    b.join_map(invite(&a, &map).await).await.unwrap();
    pushed(&b, "the home", |d| d.list.len() == 1).await;
    a.add_private_destination(TAMA).await.unwrap();
    a.remove_private_destination(TAMA, true).await.unwrap();

    // Whatever they had B told would have come before this.
    a.add_home(map, PERIMETER).await.unwrap();
    let shown = pushed(&b, "the next edit", |d| d.list.len() == 2).await;
    assert_eq!(private(&shown), [""; 0]);
    a.shutdown().await;
    b.shutdown().await;

    let stored = files(&world.dir("a").join("maps")).into_iter();
    let stored: Vec<u8> = stored.flat_map(|(_, content)| content).collect();
    for (what, bytes) in [
        ("messages to B", sent.sent()),
        ("A's map", map_history(&world.dir("a"))),
        ("A's files for the map", stored),
        ("B's map", map_history(&world.dir("b"))),
        ("B's topics", b.sink().json().into_bytes()),
    ] {
        let has = |system| mentions(&bytes, system);
        assert!(has(PERIMETER), "a home isn't found in {what} either");
        assert!(!has(AMARR) && !has(TAMA), "a private one is in {what}");
    }
}

/// Whether the ID of `system` is in `bytes`, as text or as any of the
/// numbers it could be stored or sent as.
fn mentions(bytes: &[u8], system: u32) -> bool {
    // As Automerge writes numbers: 7 bits a byte, the lowest first.
    let leb128: Vec<u8> = (0..4)
        .map(|i| (system >> (7 * i)) as u8 & 0x7f | if i < 3 { 0x80 } else { 0 })
        .collect();
    let forms = [
        system.to_string().into_bytes(),
        system.to_le_bytes().to_vec(),
        system.to_be_bytes().to_vec(),
        leb128,
    ];
    let found = |form: &Vec<u8>| bytes.windows(form.len()).any(|part| part == form);
    forms.iter().any(found)
}

// 49
#[tokio::test]
async fn removing_one_offers_an_undo_only_if_its_line_goes() {
    let world = World::new().await;
    let shell = world.open("a").await;
    let map = map(&shell, "Chain", &[JITA]).await;
    for system in [JITA, AMARR] {
        shell.add_private_destination(system).await.unwrap();
    }

    // It is a home too.
    shell.remove_private_destination(JITA, true).await.unwrap();
    pushed(&shell, "Amarr alone", |d| private(d) == ["Amarr"]).await;
    assert_eq!(undoables(&shell), []);

    shell.remove_private_destination(AMARR, true).await.unwrap();
    pushed(&shell, "no line", |d| lines(d).len() == 1).await;
    let token = only_undoable(&shell, &removed("Amarr"));

    shell.undo(map.clone(), token).await.unwrap();
    pushed(&shell, "Amarr back", |d| private(d) == ["Amarr"]).await;
    assert!(shell.undo(map, token).await.is_err(), "undone twice");

    // Removing one that isn't listed takes no line away.
    shell.remove_private_destination(TAMA, true).await.unwrap();
    assert_eq!(undoables(&shell).len(), 1);
    shell.shutdown().await;
}

// The shell reads the map again a moment after an edit to it. Its line goes
// with the private removal, which has to see the edit before that.
#[tokio::test]
async fn one_taken_off_right_after_it_stopped_being_map_wide_can_be_undone() {
    let world = World::new().await;
    let shell = Arc::new(world.open("a").await);
    let map = map(&shell, "Chain", &[JITA]).await;
    (shell.add_map_destination(map.clone(), AMARR))
        .await
        .unwrap();
    shell.add_private_destination(AMARR).await.unwrap();
    pushed(&shell, "both sorts", |d| {
        d.list.iter().any(|line| line.map_wide && line.private)
    })
    .await;

    let both = Arc::clone(&shell);
    // As a task of its own, it goes on before what the map's edit wakes has
    // read the map.
    tokio::spawn(async move {
        let mut off_private = pin!(both.remove_private_destination(AMARR, true));
        let begun = poll_fn(|cx| Poll::Ready(off_private.as_mut().poll(cx))).await;
        assert!(begun.is_pending());
        let off_map = both.remove_map_destination(map, AMARR, false);
        off_map.await.unwrap();
        // Nothing else runs meanwhile, but the settings are written.
        std::thread::sleep(Duration::from_millis(100));
        off_private.await.unwrap();
    })
    .await
    .unwrap();

    only_undoable(&shell, &removed("Amarr"));
    pushed(&shell, "the home alone", |d| d.list.len() == 1).await;
    shell.shutdown().await;
}

#[tokio::test]
async fn an_undo_leaves_one_that_was_added_again() {
    let world = World::new().await;
    let shell = world.open("a").await;
    let map = map(&shell, "Chain", &[]).await;
    shell.add_private_destination(AMARR).await.unwrap();
    shell.remove_private_destination(AMARR, true).await.unwrap();
    let token = only_undoable(&shell, &removed("Amarr"));
    shell.add_private_destination(AMARR).await.unwrap();

    shell.undo(map, token).await.unwrap();

    assert_eq!(private(&shell.get_destinations()), ["Amarr"]);
    shell.shutdown().await;
}

#[tokio::test]
async fn a_toggle_and_a_removal_with_no_map_offer_no_undo() {
    let world = World::new().await;
    let shell = world.open("a").await;
    for system in [AMARR, TAMA] {
        shell.add_private_destination(system).await.unwrap();
    }
    shell.remove_private_destination(TAMA, true).await.unwrap();
    map(&shell, "Chain", &[JITA]).await;

    // As the System panel does (L12).
    shell
        .remove_private_destination(AMARR, false)
        .await
        .unwrap();

    pushed(&shell, "the home alone", |d| private(d).is_empty()).await;
    assert_eq!(undoables(&shell), []);
    shell.shutdown().await;
}
