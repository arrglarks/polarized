//! A chain stays on the view for five minutes after its last online character
//! left it (D7 of #745), as a member's own app sees it. Which chain a wait
//! keeps is tested in `core`.

use std::sync::Arc;

use crate::changes::settle;
use crate::common::hidden_chain::{
    A, AMARR, ARR, B, BEE, HOME, JITA, Pair, Setup, drawn, hides_at, is_in, shows,
};
use crate::common::{
    Recorder, eventually, invite, offline_login, open_on_network, sso_login, view,
};
use polarized_app::Shell;
use polarized_app::topic::{
    ActiveMapView, KeptBy, KeptChain, MapView, Notice, UiMapId, UndoAction, UtcMillis,
};
use polarized_esi::fake::{FakeCharacter, MemoryKeychain};
use polarized_runtime::PRESENCE_EXPIRES_AFTER;

/// HOME and the chain that only a character anchors.
const ALL: [u32; 4] = [JITA, A, B, HOME];
const FIVE_MINUTES: u64 = 300;
/// One stargate from Jita.
const PERIMETER: u32 = 30000144;
/// Amarr VIII (Oris) - Emperor Family Academy.
const AMARR_STATION: u64 = 60008494;
const CAPSULE: u32 = 670;

impl Setup {
    /// The chain that waits, `systems`, hiding `secs` after the start.
    fn waits(&self, systems: &[u32], secs: u64) -> Vec<KeptChain> {
        vec![KeptChain {
            systems: systems.to_vec(),
            by: KeptBy::Wait {
                hides_at: UtcMillis::from(self.time.at(secs)),
            },
        }]
    }

    fn set_online(&self, id: u64, online: bool) {
        (self.time.sso).update_character(id, |character| character.online = online);
    }

    /// Lets time pass until a chain on `shell`'s active map waits, and gives
    /// the seconds since the start then.
    async fn until_it_waits(&self, shell: &Shell<Recorder>) -> u64 {
        for _ in 0..70 {
            if !view(shell).await.kept_chains.is_empty() {
                return self.time.secs();
            }
            self.pass(shell, 1).await;
        }
        panic!("no chain waits");
    }

    /// An installation with HOME, where Arr is by ESI and by its log, and the
    /// chain that waits for Bee, which has just logged off in A. Also the
    /// seconds since the start then.
    async fn with_waiting_chain(&self) -> (Shell<Recorder>, UiMapId, u64) {
        let (shell, map) = self.with_hidden_chain().await;
        self.time.start_log(ARR);
        self.time.log(ARR, "J123555");
        self.log_in(&shell, ARR, "Arr Glarks", HOME).await;
        self.log_in(&shell, BEE, "Bee", A).await;
        self.set_online(BEE, false);
        let left = self.until_it_waits(&shell).await;
        (shell, map, left)
    }

    /// It is `secs` after the start now, and all that happened on the way is
    /// that `shell` looked at the clock.
    async fn idle_until(&self, shell: &Shell<Recorder>, secs: u64) -> MapView {
        self.time.skip_to(secs);
        shell.end_waits_at(self.time.now());
        view(shell).await
    }
}

#[tokio::test]
async fn a_chain_stays_for_five_minutes_after_its_last_character_logged_off() {
    let setup = Setup::new().await;
    let (shell, _) = setup.with_hidden_chain().await;
    setup.log_in(&shell, ARR, "Arr Glarks", A).await;
    assert_eq!(view(&shell).await.kept_chains, [], "Arr anchors it");

    setup.set_online(ARR, false);
    let left = setup.until_it_waits(&shell).await;

    let waits = setup.waits(&[JITA, A, B], left + FIVE_MINUTES);
    let pushed = shows(&shell, "the chain", &ALL).await;
    assert_eq!(pushed.kept_chains, waits);
    let before = setup.idle_until(&shell, left + FIVE_MINUTES - 1).await;
    assert_eq!((drawn(&before), before.kept_chains), (ALL.to_vec(), waits));
    let after = setup.idle_until(&shell, left + FIVE_MINUTES).await;
    assert_eq!((drawn(&after), after.kept_chains), (vec![HOME], vec![]));
    shows(&shell, "the chain gone", &[HOME]).await;
    shell.shutdown().await;
}

#[tokio::test]
async fn a_relog_ends_the_wait_and_the_next_logout_starts_a_new_one() {
    let setup = Setup::new().await;
    let (shell, _) = setup.with_hidden_chain().await;
    setup.log_in(&shell, ARR, "Arr Glarks", A).await;
    setup.set_online(ARR, false);
    let left = setup.until_it_waits(&shell).await;

    setup.idle_until(&shell, left + 200).await;
    setup.set_online(ARR, true);
    setup.pass(&shell, 65).await;
    assert_eq!(view(&shell).await.kept_chains, []);
    setup.idle_until(&shell, left + FIVE_MINUTES).await;
    assert_eq!(drawn(&view(&shell).await), ALL);

    setup.set_online(ARR, false);
    let left = setup.until_it_waits(&shell).await;
    let waits = setup.waits(&[JITA, A, B], left + FIVE_MINUTES);
    assert_eq!(view(&shell).await.kept_chains, waits);
    shell.shutdown().await;
}

#[tokio::test]
async fn a_chain_waits_as_well_once_its_last_character_took_a_stargate_out() {
    let setup = Setup::new().await;
    let (shell, _) = setup.with_hidden_chain().await;
    setup.log_in(&shell, ARR, "Arr Glarks", JITA).await;

    setup.fly(&shell, ARR, PERIMETER).await;

    let shown = view(&shell).await;
    assert_eq!(drawn(&shown), ALL);
    assert_eq!(shown.kept_chains[0].systems, [JITA, A, B]);
    shell.shutdown().await;
}

/// Arr is in Amarr after that, which shows for nobody.
#[tokio::test]
async fn a_chain_waits_as_well_once_its_last_character_took_a_clone_jump_out() {
    let setup = Setup::new().await;
    let (shell, _) = setup.with_hidden_chain().await;
    setup.log_in(&shell, ARR, "Arr Glarks", A).await;

    (setup.time.sso).update_character(ARR, |arr| {
        arr.solar_system_id = AMARR;
        arr.station_id = Some(AMARR_STATION);
        arr.ship_type_id = CAPSULE;
    });
    let left = setup.until_it_waits(&shell).await;

    let shown = view(&shell).await;
    assert_eq!(is_in(&shell, ARR), Some(AMARR));
    let waits = setup.waits(&[JITA, A, B], left + FIVE_MINUTES);
    assert_eq!((drawn(&shown), shown.kept_chains), (ALL.to_vec(), waits));
    assert_eq!(shown.connections.len(), 2, "no jump was mapped");
    shell.shutdown().await;
}

/// D10.
#[tokio::test]
async fn a_home_or_a_pin_that_goes_again_during_the_wait_hides_the_chain_at_once() {
    let setup = Setup::new().await;
    let (shell, map) = setup.with_hidden_chain().await;
    setup.log_in(&shell, ARR, "Arr Glarks", A).await;
    setup.set_online(ARR, false);
    setup.until_it_waits(&shell).await;

    shell.pin_system(map.clone(), JITA).await.unwrap();
    let pinned = view(&shell).await;
    assert_eq!((drawn(&pinned), pinned.kept_chains), (ALL.to_vec(), vec![]));
    shell.unpin_system(map.clone(), JITA).await.unwrap();
    assert_eq!(drawn(&view(&shell).await), [HOME]);

    setup.set_online(ARR, true);
    setup.pass(&shell, 65).await;
    setup.set_online(ARR, false);
    setup.until_it_waits(&shell).await;
    shell.add_home(map.clone(), B).await.unwrap();
    assert_eq!(view(&shell).await.kept_chains, []);
    shell.remove_home(map, B).await.unwrap();
    assert_eq!(drawn(&view(&shell).await), [HOME]);
    shell.shutdown().await;
}

#[tokio::test]
async fn once_the_chain_is_cut_only_the_piece_with_the_system_left_stays() {
    let setup = Setup::new().await;
    let (shell, map) = setup.with_hidden_chain().await;
    setup.log_in(&shell, ARR, "Arr Glarks", JITA).await;
    setup.set_online(ARR, false);
    let left = setup.until_it_waits(&shell).await;

    (shell.remove_connection(map, format!("{A}:{B}")))
        .await
        .unwrap();

    let shown = view(&shell).await;
    assert_eq!(drawn(&shown), [JITA, B, HOME]);
    let waits = setup.waits(&[JITA, B], left + FIVE_MINUTES);
    assert_eq!(shown.kept_chains, waits);
    let told = shell.sink().last::<Notice>();
    assert!(
        matches!(told, Some(Notice::Undoable { hidden: 1, .. })),
        "only this member still saw A: {told:?}"
    );
    shell.shutdown().await;
}

#[tokio::test]
async fn the_wait_starts_and_ends_while_another_map_is_active() {
    let setup = Setup::new().await;
    let (shell, map) = setup.with_hidden_chain().await;
    setup.log_in(&shell, ARR, "Arr Glarks", A).await;
    let other = shell.create_map("Other".into()).await.unwrap();
    let before = setup.time.secs();

    setup.log_off(&shell, ARR).await;
    shell.set_active_map(map.clone()).await.unwrap();

    let shown = view(&shell).await;
    assert_eq!(drawn(&shown), ALL);
    let hides_at = hides_at(&shown).unwrap();
    let earliest = UtcMillis::from(setup.time.at(before + FIVE_MINUTES));
    let latest = UtcMillis::from(setup.time.at(setup.time.secs() + FIVE_MINUTES));
    assert!(earliest <= hides_at && hides_at <= latest);

    shell.set_active_map(other).await.unwrap();
    setup.time.skip_to(setup.time.secs() + FIVE_MINUTES);
    shell.end_waits_at(setup.time.now());
    shell.set_active_map(map).await.unwrap();
    assert_eq!(drawn(&view(&shell).await), [HOME]);
    shell.shutdown().await;
}

#[tokio::test]
async fn a_peer_that_quits_leaves_its_chain_waiting() {
    let setup = Setup::new().await;
    let pair = setup.pair().await;
    setup.log_in(&pair.ours, ARR, "Arr Glarks", A).await;
    let Pair { ours, peer, .. } = pair;
    shows(&peer, "the chain", &ALL).await;
    peer.end_waits_at(setup.time.now());

    ours.shutdown().await;

    let waits = setup.waits(&[JITA, A, B], setup.time.secs() + FIVE_MINUTES);
    eventually("the chain to wait", || async {
        let pushed = peer.sink().last::<ActiveMapView>()?.map?;
        (pushed.kept_chains == waits).then_some(())
    })
    .await;
    assert_eq!(drawn(&view(&peer).await), ALL);
    peer.shutdown().await;
}

/// It has counted for ten minutes already.
#[tokio::test]
async fn a_character_dropped_after_a_crash_gives_no_extra_time() {
    let setup = Setup::new().await;
    let (ours, map) = setup.with_hidden_chain().await;
    let sso = &setup.time.sso;
    sso.set_character(BEE, FakeCharacter::in_space(A));
    sso.will_log_in(BEE, "Bee");
    let login = sso_login(sso, Arc::new(MemoryKeychain::default()));
    let (network, dir) = (setup.world.network.clone(), setup.world.dir("bees"));
    let invite = invite(&ours, &map).await;
    let now = setup.time.now();
    // On a thread of its own, which ends without a goodbye.
    let (crash, crashes) = tokio::sync::oneshot::channel::<()>();
    let bees = std::thread::spawn(move || {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let _shell = runtime.block_on(async {
            let shell = open_on_network(&dir, &network, login).await;
            shell.join_map(invite).await.unwrap();
            shell.login_character().await.unwrap();
            shell.poll_characters_at(now).await;
            crashes.await.unwrap();
            shell
        });
        runtime.shutdown_background();
    });
    shows(&ours, "the chain", &ALL).await;

    crash.send(()).unwrap();
    eventually("Bee to be stale", || async {
        let characters = ours.get_presence().characters;
        characters.iter().any(|c| c.stale).then_some(())
    })
    .await;
    assert_eq!(drawn(&view(&ours).await), ALL, "it still counts");
    tokio::time::pause();
    tokio::time::advance(PRESENCE_EXPIRES_AFTER).await;
    tokio::time::resume();

    shows(&ours, "the chain gone", &[HOME]).await;
    let waited = |pushed: &ActiveMapView| !pushed.map.as_ref().unwrap().kept_chains.is_empty();
    let pushed = ours.sink().all::<ActiveMapView>();
    assert!(!pushed.iter().any(waited), "it never waited");
    bees.join().unwrap();
    ours.shutdown().await;
}

/// D6 and D7: the chain shows, so Arr moves there at once, but whether it is
/// there is only known once the jump is settled.
#[tokio::test]
async fn a_held_jump_into_a_chain_that_waits_changes_nothing_about_the_wait() {
    let setup = Setup::new().await;
    let (shell, _, left) = setup.with_waiting_chain().await;
    let waits = setup.waits(&[JITA, A, B], left + FIVE_MINUTES);

    // ESI goes on saying that Arr is at home.
    setup.time.log(ARR, "Jita");
    setup.pass(&shell, 1).await;
    assert_eq!(is_in(&shell, ARR), Some(JITA));
    setup.pass(&shell, 5).await;
    let held = view(&shell).await;
    assert_eq!(is_in(&shell, ARR), Some(JITA));
    assert_eq!((drawn(&held), &held.kept_chains), (ALL.to_vec(), &waits));
    assert_eq!(held.selected, Some(JITA));

    setup.pass(&shell, 60).await;
    assert_eq!(is_in(&shell, ARR), Some(HOME), "the jump was contradicted");
    assert_eq!(view(&shell).await.kept_chains, waits);
    let before = setup.idle_until(&shell, left + FIVE_MINUTES - 1).await;
    assert_eq!((drawn(&before), before.kept_chains), (ALL.to_vec(), waits));
    let after = setup.idle_until(&shell, left + FIVE_MINUTES).await;
    assert_eq!(drawn(&after), [HOME]);
    shell.shutdown().await;
}

#[tokio::test]
async fn a_chain_whose_wait_runs_out_during_a_held_jump_hides_and_sends_the_character_back() {
    let setup = Setup::new().await;
    let (shell, _, left) = setup.with_waiting_chain().await;
    setup.idle_until(&shell, left + FIVE_MINUTES - 2).await;
    setup.time.log(ARR, "Jita");
    setup.pass(&shell, 1).await;
    assert_eq!(is_in(&shell, ARR), Some(JITA));

    setup.pass(&shell, 1).await;

    assert_eq!(is_in(&shell, ARR), Some(HOME));
    let shown = view(&shell).await;
    assert_eq!((drawn(&shown), shown.selected), (vec![HOME], Some(HOME)));
    shell.shutdown().await;
}

#[tokio::test]
async fn a_held_jump_ends_the_wait_once_it_is_settled() {
    let setup = Setup::new().await;
    let (shell, ..) = setup.with_waiting_chain().await;
    setup.time.log(ARR, "Jita");
    setup.pass(&shell, 1).await;
    assert_eq!(view(&shell).await.kept_chains.len(), 1);

    (setup.time.sso).update_character(ARR, |arr| arr.solar_system_id = JITA);
    setup.pass(&shell, 10).await;

    let shown = view(&shell).await;
    assert_eq!((drawn(&shown), shown.kept_chains), (ALL.to_vec(), vec![]));
    assert_eq!(shown.connections.len(), 3, "the way from home");
    shell.shutdown().await;
}

impl Setup {
    /// Another member of `map`, which `shell` invites, where the chain is
    /// hidden.
    async fn join(&self, shell: &Shell<Recorder>, map: &UiMapId) -> Shell<Recorder> {
        let network = &self.world.network;
        let peer = open_on_network(&self.world.dir("peer"), network, offline_login()).await;
        peer.join_map(invite(shell, map).await).await.unwrap();
        shows(&peer, "the map", &[HOME]).await;
        peer
    }
}

#[tokio::test]
async fn a_chain_waits_as_well_if_its_last_character_logs_off_during_a_held_jump_within_it() {
    let setup = Setup::new().await;
    let (shell, _) = setup.with_hidden_chain().await;
    setup.time.start_log(ARR);
    setup.time.log(ARR, "J105443");
    setup.log_in(&shell, ARR, "Arr Glarks", A).await;
    // ESI asks less often whether it is online, so Arr jumps just before that.
    setup.set_online(ARR, false);
    while setup.time.secs() < 58 {
        setup.pass(&shell, 1).await;
    }
    setup.time.log(ARR, "Jita");

    let left = setup.until_it_waits(&shell).await;

    let shown = view(&shell).await;
    assert_eq!(shown.connections.len(), 2, "the jump is still held");
    let waits = setup.waits(&[JITA, A, B], left + FIVE_MINUTES);
    assert_eq!((drawn(&shown), shown.kept_chains), (ALL.to_vec(), waits));
    shell.shutdown().await;
}

/// Else the peer's chain would show for where Arr may not be.
#[tokio::test]
async fn peers_are_told_of_a_jump_into_a_chain_that_waits_only_once_it_is_settled() {
    let setup = Setup::new().await;
    let (ours, map, _) = setup.with_waiting_chain().await;
    let peer = setup.join(&ours, &map).await;

    setup.time.log(ARR, "Jita");
    // Something else about Arr changes, for the peer to hear.
    (setup.time.sso).update_character(ARR, |arr| arr.ship_name = "Held up".into());
    setup.pass(&ours, 7).await;
    assert_eq!(is_in(&ours, ARR), Some(JITA));
    eventually("the peer to hear of Arr's ship", || async {
        let characters = peer.get_presence().characters;
        let arr = characters.iter().find(|c| c.character_id.0 == ARR)?;
        (arr.ship_name.as_deref() == Some("Held up")).then_some(())
    })
    .await;
    assert_eq!(is_in(&peer, ARR), Some(HOME));
    assert_eq!(drawn(&view(&peer).await), [HOME]);

    (setup.time.sso).update_character(ARR, |arr| arr.solar_system_id = JITA);
    setup.pass(&ours, 10).await;
    shows(&peer, "the chain", &ALL).await;
    ours.shutdown().await;
    peer.shutdown().await;
}

/// D10 and D24: Arr, whose jump there is held, anchors nothing by itself.
#[tokio::test]
async fn a_chain_that_loses_its_pin_during_a_held_jump_into_it_hides_at_once() {
    let setup = Setup::new().await;
    let (shell, map, _) = setup.with_waiting_chain().await;
    shell.pin_system(map.clone(), B).await.unwrap();
    setup.time.log(ARR, "Jita");
    setup.pass(&shell, 1).await;
    assert_eq!(is_in(&shell, ARR), Some(JITA));

    shell.unpin_system(map, B).await.unwrap();

    let told = shell.sink().last::<Notice>();
    let unpinned = UndoAction::Unpinned {
        system: "J222914".into(),
        only_while_online: false,
    };
    assert!(
        matches!(&told, Some(Notice::Undoable { action, hidden: 3, .. }) if *action == unpinned),
        "{told:?}"
    );
    settle(&shell).await;
    setup.pass(&shell, 1).await;
    assert_eq!(is_in(&shell, ARR), Some(HOME));
    assert_eq!(drawn(&view(&shell).await), [HOME]);
    shell.shutdown().await;
}

/// The same when another member takes the pin off.
#[tokio::test]
async fn a_held_jump_into_a_chain_that_loses_its_pin_starts_no_wait() {
    let setup = Setup::new().await;
    let (ours, map, _) = setup.with_waiting_chain().await;
    let peer = setup.join(&ours, &map).await;
    ours.pin_system(map.clone(), B).await.unwrap();
    shows(&peer, "the pinned chain", &ALL).await;
    setup.time.log(ARR, "Jita");
    setup.pass(&ours, 1).await;
    assert_eq!(is_in(&ours, ARR), Some(JITA));

    peer.unpin_system(map, B).await.unwrap();

    shows(&ours, "the chain gone", &[HOME]).await;
    assert_eq!(is_in(&ours, ARR), Some(HOME));
    ours.shutdown().await;
    peer.shutdown().await;
}
