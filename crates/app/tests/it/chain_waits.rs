//! A chain stays on the view for five minutes after its last online character
//! left it (D7 of #745), as a member's own app sees it. Which chain a wait
//! keeps is tested in `core`.

use std::sync::Arc;

use crate::common::{Recorder, eventually, invite, open_on_network, sso_login};
use crate::hidden_chains::{A, ARR, B, BEE, HOME, JITA, Pair, Setup, drawn, shows, view};
use polarized_app::Shell;
use polarized_app::topic::{ActiveMapView, KeptBy, KeptChain, MapView, Notice, UtcMillis};
use polarized_esi::fake::{FakeCharacter, MemoryKeychain};
use polarized_runtime::PRESENCE_EXPIRES_AFTER;

/// HOME and the chain that only a character anchors.
const ALL: [u32; 4] = [JITA, A, B, HOME];
const FIVE_MINUTES: u64 = 300;
/// One stargate from Jita.
const PERIMETER: u32 = 30000144;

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
    let KeptBy::Wait { hides_at } = shown.kept_chains[0].by;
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
