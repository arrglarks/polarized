//! The undo of Unpin (#335) and Remove home, and what their toast says (D22 to
//! D24 of #745): only one that takes the chain's last home or pin gets them.
//! What undoing Remove home writes is tested in `runtime`.

use crate::common::Recorder;
use crate::hidden_chains::{A, AMARR, ARR, B, HOME, JITA, Setup, drawn, shows, view};
use polarized_app::Shell;
use polarized_app::topic::{Notice, UiMapId, UndoAction};

/// The chain A – B – JITA shows, and so does HOME.
const ALL: [u32; 4] = [JITA, A, B, HOME];

fn unpinned(system: &str, only_while_online: bool) -> UndoAction {
    UndoAction::Unpinned {
        system: system.into(),
        only_while_online,
    }
}

fn removed_home(system: &str, only_while_online: bool) -> UndoAction {
    UndoAction::RemovedHome {
        system: system.into(),
        only_while_online,
    }
}

/// What each undo toast said, in order: its action, and how many systems it
/// says are hidden.
fn told(shell: &Shell<Recorder>) -> Vec<(UndoAction, u32)> {
    let toasts = shell.sink().all::<Notice>().into_iter();
    toasts
        .filter_map(|notice| match notice {
            Notice::Undoable { action, hidden, .. } => Some((action, hidden)),
            _ => None,
        })
        .collect()
}

/// The latest undo toast's token.
fn token(shell: &Shell<Recorder>) -> u32 {
    match shell.sink().last::<Notice>() {
        Some(Notice::Undoable { token, .. }) => token,
        other => panic!("expected an Undoable notice, got {other:?}"),
    }
}

async fn undo(shell: &Shell<Recorder>, map: &UiMapId) {
    shell.undo(map.clone(), token(shell)).await.unwrap();
}

#[tokio::test]
async fn taking_a_chains_last_pin_or_home_says_how_many_systems_that_hid_and_undo_shows_them() {
    let setup = Setup::new().await;
    let (shell, map) = setup.with_hidden_chain().await;

    shell.pin_system(map.clone(), JITA).await.unwrap();
    shell.unpin_system(map.clone(), JITA).await.unwrap();
    assert_eq!(told(&shell), [(unpinned("Jita", false), 3)]);
    assert_eq!(drawn(&view(&shell).await), [HOME]);
    undo(&shell, &map).await;
    let shown = view(&shell).await;
    assert_eq!(drawn(&shown), ALL);
    assert!(shown.systems[0].pinned, "Jita");

    shell.unpin_system(map.clone(), JITA).await.unwrap();
    shell.add_home(map.clone(), B).await.unwrap();
    shell.remove_home(map.clone(), B).await.unwrap();
    assert_eq!(told(&shell)[2..], [(removed_home("J222914", false), 3)]);
    assert_eq!(drawn(&view(&shell).await), [HOME]);
    undo(&shell, &map).await;
    let shown = view(&shell).await;
    assert_eq!(drawn(&shown), ALL);
    assert_eq!(shown.homes, [HOME, B]);
    shell.shutdown().await;
}

#[tokio::test]
async fn a_chain_with_only_characters_left_is_said_to_show_while_one_is_online() {
    let setup = Setup::new().await;
    let (shell, map) = setup.with_hidden_chain().await;
    setup.log_in(&shell, ARR, "Arr Glarks", A).await;

    shell.pin_system(map.clone(), JITA).await.unwrap();
    shell.unpin_system(map.clone(), JITA).await.unwrap();
    shell.add_home(map.clone(), B).await.unwrap();
    shell.remove_home(map.clone(), B).await.unwrap();

    let both = [
        (unpinned("Jita", true), 0),
        (removed_home("J222914", true), 0),
    ];
    assert_eq!(told(&shell), both);
    assert_eq!(drawn(&view(&shell).await), ALL);
    shell.shutdown().await;
}

#[tokio::test]
async fn a_system_without_connections_is_only_named_with_or_without_a_character_in_it() {
    let setup = Setup::new().await;
    let (shell, map) = setup.with_hidden_chain().await;
    const ALONE: u32 = 31000005;
    shell.pin_system(map.clone(), AMARR).await.unwrap();
    shell.unpin_system(map.clone(), AMARR).await.unwrap();
    shell.add_home(map.clone(), AMARR).await.unwrap();
    shell.remove_home(map.clone(), AMARR).await.unwrap();
    assert_eq!(drawn(&view(&shell).await), [HOME]);

    shell.pin_system(map.clone(), ALONE).await.unwrap();
    setup.log_in(&shell, ARR, "Arr Glarks", ALONE).await;
    shell.unpin_system(map.clone(), ALONE).await.unwrap();

    let named = [
        (unpinned("Amarr", false), 0),
        (removed_home("Amarr", false), 0),
        (unpinned("Thera", false), 0),
    ];
    assert_eq!(told(&shell), named);
    assert_eq!(drawn(&view(&shell).await), [ALONE, HOME], "Arr is there");
    shell.shutdown().await;
}

#[tokio::test]
async fn a_chain_with_another_home_or_pin_gets_no_message() {
    let setup = Setup::new().await;
    let (shell, map) = setup.with_hidden_chain().await;
    shell.pin_system(map.clone(), JITA).await.unwrap();
    shell.pin_system(map.clone(), A).await.unwrap();
    shell.add_home(map.clone(), A).await.unwrap();
    shell.add_home(map.clone(), B).await.unwrap();

    // Another home, then a pin on the same system, then one elsewhere.
    shell.remove_home(map.clone(), B).await.unwrap();
    shell.remove_home(map.clone(), A).await.unwrap();
    shell.unpin_system(map.clone(), A).await.unwrap();
    // Not a home, and not pinned.
    shell.remove_home(map.clone(), A).await.unwrap();
    shell.unpin_system(map.clone(), B).await.unwrap();

    assert_eq!(told(&shell), []);
    assert_eq!(drawn(&view(&shell).await), ALL);
    shell.shutdown().await;
}

/// An old mark's undo would do nothing (D23), so none is offered.
#[tokio::test]
async fn a_home_that_an_earlier_version_removed_gets_no_undo() {
    let setup = Setup::new().await;
    let (shell, map) = setup.with_hidden_chain().await;
    shell.add_home(map.clone(), AMARR).await.unwrap();
    shell.mark_system_removed(map.clone(), AMARR).await.unwrap();
    assert_eq!(drawn(&view(&shell).await), [AMARR, HOME]);
    shell.select_system(map.clone(), Some(AMARR)).await.unwrap();

    shell.remove_home(map.clone(), AMARR).await.unwrap();

    assert_eq!(told(&shell), []);
    let shown = view(&shell).await;
    assert_eq!((drawn(&shown), shown.selected), (vec![HOME], None));
    shell.shutdown().await;
}

#[tokio::test]
async fn the_member_who_acted_gets_the_toast_and_the_undo_reaches_the_peers() {
    let setup = Setup::new().await;
    let pair = setup.pair().await;
    pair.ours.add_home(pair.map.clone(), B).await.unwrap();
    pair.both_show("the home's chain", &ALL).await;

    pair.ours.remove_home(pair.map.clone(), B).await.unwrap();
    pair.both_show("the chain gone", &[HOME]).await;
    undo(&pair.ours, &pair.map).await;

    pair.both_show("the chain back", &ALL).await;
    assert_eq!(told(&pair.peer), []);
    pair.shutdown().await;
}

#[tokio::test]
async fn hiding_the_selected_system_clears_the_selection_and_undo_leaves_it_clear() {
    let setup = Setup::new().await;
    let (shell, map) = setup.with_hidden_chain().await;
    shell.add_home(map.clone(), B).await.unwrap();
    shell.select_system(map.clone(), Some(A)).await.unwrap();

    shell.remove_home(map.clone(), B).await.unwrap();
    assert_eq!(view(&shell).await.selected, None);

    undo(&shell, &map).await;
    // The panel stays closed until it's opened again (#297).
    let shown = shows(&shell, "the chain back", &ALL).await;
    assert_eq!(shown.selected, None);
    shell.shutdown().await;
}

#[tokio::test]
async fn a_newer_undoable_action_refuses_the_older_ones_token() {
    let setup = Setup::new().await;
    let (shell, map) = setup.with_hidden_chain().await;
    shell.pin_system(map.clone(), JITA).await.unwrap();
    shell.unpin_system(map.clone(), JITA).await.unwrap();
    let older = token(&shell);
    shell.add_home(map.clone(), AMARR).await.unwrap();
    shell.remove_home(map.clone(), AMARR).await.unwrap();

    assert!(shell.undo(map.clone(), older).await.is_err());
    assert_eq!(drawn(&view(&shell).await), [HOME]);
    shell.shutdown().await;
}
