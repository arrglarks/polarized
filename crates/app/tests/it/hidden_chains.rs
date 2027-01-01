//! Chains that nothing anchors are hidden (#745): what the shell makes of
//! which chains show, here and at the map's other members. Which chain shows
//! for what is tested in `core`. D numbers are those of #745.

use std::sync::Arc;
use std::time::{Duration, SystemTime};

use crate::changes::settle;
use crate::common::kill_world::{KillWorld, MINUTE};
use crate::common::timeline::Timeline;
use crate::common::{Recorder, eventually, invite, map_history, offline_login, open_on_network};
use polarized_app::topic::{
    ActiveMapView, CharacterId, ConnectionPick, Destinations, KeptBy, Kills, LeadsTo, MapView,
    MassState, Notice, Presence, PresenceShown, ScanGroup, ShipShown, SignatureGroup, UiMapId,
    UndoAction, UtcMillis,
};
use polarized_app::{ErrorKind, Network, OpenOptions, Shell, TorStatus};
use tokio::sync::watch;

pub const ARR: u64 = 2112625428;
pub const BEE: u64 = 2112625429;

/// The map's home, which nothing is connected to.
pub const HOME: u32 = 31000709;
/// The chain A – B – JITA, which nothing anchors by itself.
pub const A: u32 = 31000007;
pub const B: u32 = 31000023;
pub const JITA: u32 = 30000142;
/// Not on the map.
pub const AMARR: u32 = 30002187;
const THERA: u32 = 31000005;

const SCAN: &str =
    "ABC-123\tCosmic Signature\tGas Site\tBarren Perimeter Reservoir\t100.0%\t1 AU\n";

/// The timeline, and a network with a second member.
pub struct Setup {
    pub time: Timeline,
    pub world: KillWorld,
}

/// Our installation, a peer that has the same map open, and the map.
pub struct Pair {
    pub ours: Shell<Recorder>,
    pub peer: Shell<Recorder>,
    pub map: UiMapId,
}

impl Setup {
    pub async fn new() -> Self {
        Self {
            time: Timeline::new().await,
            world: KillWorld::new().await,
        }
    }

    /// An installation with a map that has HOME and the hidden chain.
    pub async fn with_hidden_chain(&self) -> (Shell<Recorder>, UiMapId) {
        let (shell, map) = self.with_only_the_hidden_chain().await;
        shell.add_home(map.clone(), HOME).await.unwrap();
        (shell, map)
    }

    /// The same without HOME, so nothing shows.
    async fn with_only_the_hidden_chain(&self) -> (Shell<Recorder>, UiMapId) {
        let shell = self.time.open_with(self.world.options()).await;
        let map = shell.create_map("Chain".into()).await.unwrap();
        shell.connect(map.clone(), A, B).await.unwrap();
        shell.connect(map.clone(), B, JITA).await.unwrap();
        (shell, map)
    }

    /// The same with a peer on the map.
    pub async fn pair(&self) -> Pair {
        let (ours, map) = self.with_hidden_chain().await;
        let network = &self.world.network;
        let peer = open_on_network(&self.world.dir("peer"), network, offline_login()).await;
        peer.join_map(invite(&ours, &map).await).await.unwrap();
        shows(&peer, "the map", &[HOME]).await;
        Pair { ours, peer, map }
    }

    /// Logs a character in, online in space in `system`.
    pub async fn log_in(&self, shell: &Shell<Recorder>, id: u64, name: &str, system: u32) {
        self.time.log_in(shell, id, name, system).await;
        self.pass(shell, 5).await;
    }

    pub async fn fly(&self, shell: &Shell<Recorder>, id: u64, system: u32) {
        (self.time.sso).update_character(id, |c| c.solar_system_id = system);
        self.pass(shell, 10).await;
    }

    /// Character `id` logs off in the game. ESI is asked for that less often
    /// than for the location.
    pub async fn log_off(&self, shell: &Shell<Recorder>, id: u64) {
        self.time.sso.update_character(id, |c| c.online = false);
        self.pass(shell, 65).await;
    }

    pub async fn pass(&self, shell: &Shell<Recorder>, secs: u64) {
        self.time.run_to(shell, self.time.secs() + secs).await;
    }
}

impl Pair {
    pub async fn both_show(&self, what: &str, systems: &[u32]) {
        shows(&self.ours, what, systems).await;
        shows(&self.peer, what, systems).await;
    }

    pub async fn shutdown(self) {
        self.ours.shutdown().await;
        self.peer.shutdown().await;
    }
}

/// What the active map shows.
pub async fn view(shell: &Shell<Recorder>) -> MapView {
    shell.get_active_map_view().await.unwrap().map.unwrap()
}

/// The systems `view` shows. Nothing else on it may be of any other.
pub fn drawn(view: &MapView) -> Vec<u32> {
    let systems: Vec<u32> = view.systems.iter().map(|s| s.id).collect();
    for c in &view.connections {
        assert!(systems.contains(&c.a) && systems.contains(&c.b), "{c:?}");
    }
    systems
}

/// Waits until `shell` was pushed a view of just `systems`, in the order of
/// their IDs.
pub async fn shows(shell: &Shell<Recorder>, what: &str, systems: &[u32]) -> MapView {
    eventually(&format!("{what}: {systems:?}"), || async {
        let pushed = shell.sink().last::<ActiveMapView>()?.map?;
        (drawn(&pushed) == systems).then_some(pushed)
    })
    .await
}

/// When the first chain on `view` that nothing anchors hides, if it waits.
pub fn hides_at(view: &MapView) -> Option<UtcMillis> {
    match view.kept_chains.first()?.by {
        KeptBy::Wait { hides_at } => Some(hides_at),
        KeptBy::Panel | KeptBy::Route => None,
    }
}

/// Waits until `shell` was pushed a chain that stays for a while after its last
/// character left (D7), and lets that time pass.
pub async fn waits_over(shell: &Shell<Recorder>) {
    let hides_at = eventually("a chain that waits", || async {
        hides_at(&shell.sink().last::<ActiveMapView>()?.map?)
    })
    .await;
    let since_1970 = Duration::from_millis(hides_at.0.try_into().unwrap());
    shell.end_waits_at(SystemTime::UNIX_EPOCH + since_1970);
}

/// The system our character `id` is shown in on the active map.
pub fn is_in(shell: &Shell<Recorder>, id: u64) -> Option<u32> {
    let characters = shell.get_presence().characters;
    let found = characters.into_iter().find(|c| c.character_id.0 == id)?;
    found.system_id
}

#[tokio::test]
async fn a_character_logging_in_brings_its_whole_chain_back_for_everyone_and_writes_nothing() {
    let setup = Setup::new().await;
    let pair = setup.pair().await;
    // Switching it on puts it on the roster, so it comes online after that.
    (setup.time)
        .log_in(&pair.ours, ARR, "Arr Glarks", AMARR)
        .await;
    setup.log_off(&pair.ours, ARR).await;
    eventually("Arr on the peer's roster", || async {
        let offline = pair.peer.get_presence().offline;
        (offline.iter().any(|c| c.character_id.0 == ARR)).then_some(())
    })
    .await;
    let before = map_history(&setup.world.dir("peer"));

    // In K-space, at the end of the chain.
    setup.time.sso.update_character(ARR, |arr| {
        arr.online = true;
        arr.solar_system_id = JITA;
    });
    setup.pass(&pair.ours, 65).await;

    let all = [JITA, A, B, HOME];
    pair.both_show("the chain back", &all).await;
    let shown = view(&pair.peer).await;
    assert_eq!(shown.connections.len(), 2);

    setup.log_off(&pair.ours, ARR).await;
    waits_over(&pair.ours).await;
    waits_over(&pair.peer).await;
    pair.both_show("the chain gone", &[HOME]).await;
    assert!(map_history(&setup.world.dir("peer")) == before);
    pair.shutdown().await;
}

#[tokio::test]
async fn a_chain_leaves_the_view_with_its_last_character_pin_or_home() {
    let setup = Setup::new().await;
    let (shell, map) = setup.with_hidden_chain().await;
    let all = [JITA, A, B, HOME];
    assert_eq!(drawn(&view(&shell).await), [HOME]);

    shell.pin_system(map.clone(), JITA).await.unwrap();
    assert_eq!(drawn(&view(&shell).await), all);
    shell.add_home(map.clone(), B).await.unwrap();
    shell.unpin_system(map.clone(), JITA).await.unwrap();
    assert_eq!(drawn(&view(&shell).await), all, "B is a home");
    setup.log_in(&shell, ARR, "Arr Glarks", A).await;
    shell.remove_home(map.clone(), B).await.unwrap();
    assert_eq!(drawn(&view(&shell).await), all, "Arr is in A");

    setup.fly(&shell, ARR, AMARR).await;

    // It jumped there from A, which maps the way and so takes it along.
    let further = [JITA, AMARR, A, B, HOME];
    assert_eq!(drawn(&view(&shell).await), further);
    setup.log_off(&shell, ARR).await;
    waits_over(&shell).await;
    shows(&shell, "the chain gone", &[HOME]).await;
    shell.shutdown().await;
}

/// D49: doing what the hint on an empty map says shows the chain.
#[tokio::test]
async fn an_empty_map_says_that_it_has_hidden_chains_until_a_pin_or_a_home_shows_them() {
    let setup = Setup::new().await;
    let (shell, map) = setup.with_only_the_hidden_chain().await;
    let all = [JITA, A, B];
    let empty = shows(&shell, "an empty map", &[]).await;
    assert!(empty.has_hidden_chains);

    shell.pin_system(map.clone(), JITA).await.unwrap();
    let shown = shows(&shell, "the pinned chain", &all).await;
    assert!(!shown.has_hidden_chains);

    shell.unpin_system(map.clone(), JITA).await.unwrap();
    let empty = shows(&shell, "an empty map again", &[]).await;
    assert!(empty.has_hidden_chains);

    shell.add_home(map, B).await.unwrap();
    let shown = shows(&shell, "the home's chain", &all).await;
    assert!(!shown.has_hidden_chains);
    shell.shutdown().await;
}

#[tokio::test]
async fn hiding_the_selected_systems_chain_clears_the_selection() {
    let setup = Setup::new().await;
    let (shell, map) = setup.with_hidden_chain().await;
    shell.pin_system(map.clone(), JITA).await.unwrap();
    shell.select_system(map.clone(), Some(A)).await.unwrap();

    shell.unpin_system(map.clone(), JITA).await.unwrap();

    shell.pin_system(map.clone(), JITA).await.unwrap();
    let shown = view(&shell).await;
    assert_eq!(drawn(&shown), [JITA, A, B, HOME]);
    assert_eq!(shown.selected, None);
    shell.shutdown().await;
}

/// D30.
#[tokio::test]
async fn connecting_a_hidden_system_to_one_that_shows_brings_its_whole_chain_back() {
    let setup = Setup::new().await;
    let pair = setup.pair().await;
    let (ours, map) = (&pair.ours, &pair.map);

    ours.connect(map.clone(), HOME, B).await.unwrap();

    pair.both_show("the chain back", &[JITA, A, B, HOME]).await;
    remove_connection(ours, map, HOME, B).await;
    pair.both_show("the chain gone again", &[HOME]).await;
    pair.shutdown().await;
}

/// D30, for "Leads to" on an unclaimed signature and on a founding one.
#[tokio::test]
async fn naming_a_hidden_system_brings_its_whole_chain_back() {
    let setup = Setup::new().await;
    let pair = setup.pair().await;
    let (ours, map) = (&pair.ours, &pair.map);
    let abc = || "ABC-123".to_string();
    let wormhole = (ScanGroup::Signature, SignatureGroup::Wormhole);
    (ours.add_signature(map.clone(), HOME, abc(), wormhole.0, wormhole.1, None))
        .await
        .unwrap();
    let lead = |target| ours.lead_to(map.clone(), HOME, abc(), target, ConnectionPick::Decide);

    assert_eq!(lead(B).await.unwrap(), LeadsTo::Done);
    pair.both_show("the chain back", &[JITA, A, B, HOME]).await;
    (ours.lead_to_unknown(map.clone(), HOME, abc()))
        .await
        .unwrap();
    pair.both_show("the chain gone again", &[HOME]).await;

    assert_eq!(lead(AMARR).await.unwrap(), LeadsTo::Done);
    pair.both_show("another system", &[AMARR, HOME]).await;
    assert_eq!(lead(B).await.unwrap(), LeadsTo::Done);
    pair.both_show("the chain in its place", &[JITA, A, B, HOME])
        .await;
    let founded = format!("{}:{}@{HOME}/ABC-123", HOME.min(B), HOME.max(B));
    ours.remove_connection(map.clone(), founded).await.unwrap();
    pair.both_show("the chain gone once more", &[HOME]).await;
    pair.shutdown().await;
}

/// Removes connection `a`-`b` as the Connection panel does, and returns the
/// undo toast's token and words.
async fn remove_connection(
    shell: &Shell<Recorder>,
    map: &UiMapId,
    a: u32,
    b: u32,
) -> (u32, UndoAction) {
    let connection = format!("{}:{}", a.min(b), a.max(b));
    let remove = shell.remove_connection(map.clone(), connection);
    remove.await.unwrap();
    last_undoable(shell)
}

/// The undo toast's token and words.
fn last_undoable(shell: &Shell<Recorder>) -> (u32, UndoAction) {
    match shell.sink().last::<Notice>() {
        Some(Notice::Undoable { token, action, .. }) => (token, action),
        other => panic!("expected an Undoable notice, got {other:?}"),
    }
}

/// D12.
#[tokio::test]
async fn what_lies_beyond_a_removed_connection_shows_while_something_anchors_it() {
    let setup = Setup::new().await;
    let pair = setup.pair().await;
    let (ours, map) = (&pair.ours, &pair.map);
    let all = [JITA, A, B, HOME];
    let cut_off = async |anchor: &str| {
        ours.connect(map.clone(), HOME, B).await.unwrap();
        for shell in [ours, &pair.peer] {
            has_connections(shell, &format!("the way to B, with {anchor}"), 3).await;
        }
        remove_connection(ours, map, HOME, B).await;
        for shell in [ours, &pair.peer] {
            let shown = has_connections(shell, &format!("what {anchor} shows"), 2).await;
            assert_eq!(drawn(&shown), all, "{anchor}");
            settle(shell).await;
        }
    };

    ours.pin_system(map.clone(), JITA).await.unwrap();
    cut_off("a pin").await;
    ours.unpin_system(map.clone(), JITA).await.unwrap();
    pair.both_show("nothing without the pin", &[HOME]).await;

    ours.add_home(map.clone(), A).await.unwrap();
    cut_off("a home").await;
    ours.remove_home(map.clone(), A).await.unwrap();
    pair.both_show("nothing without the home", &[HOME]).await;

    setup.log_in(ours, ARR, "Arr Glarks", A).await;
    cut_off("a character").await;
    setup.log_off(ours, ARR).await;
    waits_over(ours).await;
    waits_over(&pair.peer).await;
    pair.both_show("nothing without the character", &[HOME])
        .await;
    pair.shutdown().await;
}

/// Waits until `shell` was pushed a view with `count` connections.
async fn has_connections(shell: &Shell<Recorder>, what: &str, count: usize) -> MapView {
    eventually(&format!("{what}: {count} connections"), || async {
        let pushed = shell.sink().last::<ActiveMapView>()?.map?;
        (pushed.connections.len() == count).then_some(pushed)
    })
    .await
}

/// Logs Arr in, whose location is hidden, in A. Only `ours` ever knows of Arr
/// there.
async fn log_in_unseen_by_the_peer(setup: &Setup, pair: &Pair) {
    let (ours, map) = (&pair.ours, &pair.map);
    setup.log_in(ours, ARR, "Arr Glarks", HOME).await;
    let hidden = PresenceShown {
        location: false,
        ship: ShipShown::WithName,
    };
    (ours.set_presence_shown(CharacterId(ARR), map.clone(), hidden))
        .await
        .unwrap();
    // Only then does it go to A, so that the peer never saw it there.
    setup.log_off(ours, ARR).await;
    setup.time.sso.update_character(ARR, |arr| {
        arr.online = true;
        arr.solar_system_id = A;
    });
    setup.pass(ours, 65).await;
}

/// D16: what a removal takes doesn't depend on who is online where. Only
/// `ours` knows of Arr in what lies beyond.
#[tokio::test]
async fn members_who_know_of_different_characters_remove_the_same() {
    let setup = Setup::new().await;
    let pair = setup.pair().await;
    let (ours, peer, map) = (&pair.ours, &pair.peer, &pair.map);
    ours.connect(map.clone(), HOME, B).await.unwrap();
    log_in_unseen_by_the_peer(&setup, &pair).await;
    for shell in [ours, peer] {
        has_connections(shell, "the way to B", 3).await;
    }

    // Each removes it in turn, and undoes that.
    let mut removals = Vec::new();
    for (remover, other) in [(ours, peer), (peer, ours)] {
        let (token, action) = remove_connection(remover, map, HOME, B).await;
        shows(peer, "nothing beyond, for the peer", &[HOME]).await;
        let mine = has_connections(ours, "what lies beyond, for Arr", 2).await;
        assert_eq!(drawn(&mine), [JITA, A, B, HOME]);
        // A pin shows the peer what is left there. The remover has to keep
        // the removal's undo.
        other.pin_system(map.clone(), JITA).await.unwrap();
        let mut theirs = has_connections(peer, "what is left", 2).await;
        theirs.selected = None;
        other.unpin_system(map.clone(), JITA).await.unwrap();
        shows(peer, "nothing beyond again", &[HOME]).await;
        remover.undo(map.clone(), token).await.unwrap();
        for shell in [ours, peer] {
            has_connections(shell, "the way to B again", 3).await;
        }
        removals.push((action, theirs));
    }
    assert_eq!(removals[0], removals[1]);
    pair.shutdown().await;
}

/// D16 again: nor does what correcting where a hole leads takes. Everything
/// beyond the old hole stays.
#[tokio::test]
async fn members_who_know_of_different_characters_correct_a_hole_the_same() {
    let setup = Setup::new().await;
    let pair = setup.pair().await;
    let (ours, peer, map) = (&pair.ours, &pair.peer, &pair.map);
    let abc = || "ABC-123".to_string();
    let wormhole = (ScanGroup::Signature, SignatureGroup::Wormhole);
    (ours.add_signature(map.clone(), HOME, abc(), wormhole.0, wormhole.1, None))
        .await
        .unwrap();
    (ours.lead_to(map.clone(), HOME, abc(), B, ConnectionPick::Decide))
        .await
        .unwrap();
    log_in_unseen_by_the_peer(&setup, &pair).await;
    for shell in [ours, peer] {
        has_connections(shell, "the way to B", 3).await;
    }

    // Each points it at Amarr in turn, and undoes that.
    let mut corrections = Vec::new();
    for (corrector, other) in [(ours, peer), (peer, ours)] {
        let led = corrector.lead_to(map.clone(), HOME, abc(), AMARR, ConnectionPick::Decide);
        assert_eq!(led.await.unwrap(), LeadsTo::Done);
        let (token, action) = last_undoable(corrector);
        shows(peer, "nothing beyond the old hole", &[AMARR, HOME]).await;
        let all = [JITA, AMARR, A, B, HOME];
        shows(ours, "what lies beyond, for Arr", &all).await;
        // The pin shows the peer what is left there.
        other.pin_system(map.clone(), JITA).await.unwrap();
        let mut theirs = has_connections(peer, "what is left", 3).await;
        theirs.selected = None;
        other.unpin_system(map.clone(), JITA).await.unwrap();
        shows(peer, "nothing beyond again", &[AMARR, HOME]).await;
        corrector.undo(map.clone(), token).await.unwrap();
        for shell in [ours, peer] {
            shows(shell, "the way to B again", &[JITA, A, B, HOME]).await;
        }
        corrections.push((action, theirs));
    }
    assert_eq!(corrections[0], corrections[1]);
    pair.shutdown().await;
}

/// Which signatures systems A and B have, on `view`.
fn signatures_of_a_and_b(view: &MapView) -> Vec<&str> {
    let cards = view.systems.iter().filter(|s| [A, B].contains(&s.id));
    cards
        .flat_map(|card| &card.signatures)
        .map(|s| s.sig_id.as_str())
        .collect()
}

/// D28 and D16: what a jump writes doesn't depend on who is online where
/// either. Only `ours` knows of Arr, whose location is hidden.
#[tokio::test]
async fn members_who_know_of_different_characters_replace_a_dead_connection_alike() {
    const DEE: u64 = 2112625430;
    let setup = Setup::new().await;
    let theirs = Timeline::new().await;
    let (ours, map) = setup.with_hidden_chain().await;
    let peer = theirs.open_with(setup.world.options()).await;
    peer.join_map(invite(&ours, &map).await).await.unwrap();
    setup.log_in(&ours, ARR, "Arr Glarks", HOME).await;
    let hidden = PresenceShown {
        location: false,
        ship: ShipShown::WithName,
    };
    (ours.set_presence_shown(CharacterId(ARR), map.clone(), hidden))
        .await
        .unwrap();
    setup.log_off(&ours, ARR).await;
    setup.time.sso.update_character(ARR, |arr| {
        arr.online = true;
        arr.solar_system_id = JITA;
    });
    setup.pass(&ours, 65).await;
    has_connections(&ours, "the chain, for Arr", 2).await;
    shows(&peer, "nothing of it", &[HOME]).await;

    // Each has a character jump over A – B, two days after the last jump.
    let link = format!("{A}:{B}");
    let mut replaced = Vec::new();
    for (jumper, time, id, days) in [(&ours, &setup.time, BEE, 3), (&peer, &theirs, DEE, 6)] {
        for (system, sig_id) in [(A, "AAA-111"), (B, "BBB-222")] {
            let (group, kind) = (ScanGroup::Signature, SignatureGroup::Wormhole);
            ours.add_signature(map.clone(), system, sig_id.into(), group, kind, None)
                .await
                .unwrap();
            ours.claim_signature(map.clone(), link.clone(), system, Some(sig_id.into()))
                .await
                .unwrap();
        }
        ours.report_mass(map.clone(), link.clone(), MassState::Critical)
            .await
            .unwrap();
        ours.mark_collapsed(map.clone(), link.clone())
            .await
            .unwrap();

        time.skip_to(days * 24 * 3600);
        time.log_in(jumper, id, "Jumper", B).await;
        time.run_to(jumper, time.secs() + 5).await;
        for shell in [&ours, &peer] {
            eventually("the collapsed connection", || async {
                let pushed = shell.sink().last::<ActiveMapView>()?.map?;
                let old = pushed.connections.iter().find(|c| c.id == link)?;
                (old.collapsed && signatures_of_a_and_b(&pushed).len() == 2).then_some(())
            })
            .await;
        }
        let jumped_after = time.now();
        time.sso.update_character(id, |c| c.solar_system_id = A);
        time.run_to(jumper, time.secs() + 10).await;

        for shell in [&ours, &peer] {
            let (shown, mut hole) = eventually("the new hole", || async {
                let pushed = shell.sink().last::<ActiveMapView>()?.map?;
                let hole = pushed.connections.iter().find(|c| c.id == link)?.clone();
                (!hole.collapsed).then_some((pushed, hole))
            })
            .await;
            assert_eq!(shown.connections.len(), 2);
            assert_eq!(signatures_of_a_and_b(&shown), Vec::<&str>::new());
            assert_eq!(hole.reported.mass, None);
            let first_seen = Duration::from_millis(hole.first_seen.0.try_into().unwrap());
            assert!(SystemTime::UNIX_EPOCH + first_seen >= jumped_after);
            hole.first_seen = UtcMillis(0);
            replaced.push(hole);
        }
        time.sso.update_character(id, |c| c.online = false);
        time.run_to(jumper, time.secs() + 65).await;
    }
    replaced.dedup();
    assert_eq!(replaced.len(), 1, "the same everywhere: {replaced:?}");
    ours.shutdown().await;
    peer.shutdown().await;
}

/// D31: nothing goes into a system that isn't showing.
#[tokio::test]
async fn a_hidden_system_cannot_be_selected_and_takes_no_paste() {
    let setup = Setup::new().await;
    let (shell, map) = setup.with_hidden_chain().await;

    let refused = shell.select_system(map.clone(), Some(A)).await.unwrap_err();
    assert_eq!(refused.kind, ErrorKind::InvalidArgument);
    shell
        .paste_scan(map.clone(), Some(A), SCAN.into())
        .await
        .unwrap();
    let told = shell.sink().last::<Notice>().unwrap();
    let ignored = Notice::PasteIgnored {
        reason: "J105443 isn't showing on the map".into(),
    };
    assert_eq!(told, ignored);

    shell.pin_system(map.clone(), JITA).await.unwrap();
    shell.select_system(map.clone(), Some(A)).await.unwrap();
    let shown = view(&shell).await;
    assert_eq!(shown.selected, Some(A));
    let card = shown.systems.iter().find(|s| s.id == A).unwrap();
    assert_eq!(card.signatures, vec![], "the scan stayed out");
    shell.shutdown().await;
}

/// D31.
#[tokio::test]
async fn a_destination_in_a_hidden_chain_is_listed_as_not_showing() {
    let setup = Setup::new().await;
    let (shell, map) = setup.with_hidden_chain().await;
    shell.add_private_destination(JITA).await.unwrap();
    let jita_is = async |showing: bool| {
        eventually(&format!("Jita showing: {showing}"), || async {
            let pushed = shell.sink().last::<Destinations>()?;
            let jita = pushed.list.iter().find(|d| d.system_id == JITA)?;
            (jita.showing == showing).then_some(())
        })
        .await;
    };
    jita_is(false).await;

    shell.pin_system(map.clone(), A).await.unwrap();
    jita_is(true).await;
    shell.unpin_system(map, A).await.unwrap();
    jita_is(false).await;
    shell.shutdown().await;
}

/// D51: as an earlier version wrote them offline, before it was updated.
#[tokio::test]
async fn old_marks_that_arrive_from_a_peer_stay_whoever_logs_in_there() {
    let setup = Setup::new().await;
    let pair = setup.pair().await;
    let (ours, peer, map) = (&pair.ours, &pair.peer, &pair.map);
    ours.pin_system(map.clone(), JITA).await.unwrap();
    pair.both_show("the pinned chain", &[JITA, A, B, HOME])
        .await;

    for system in [A, B] {
        peer.mark_system_removed(map.clone(), system).await.unwrap();
    }
    pair.both_show("what has no mark", &[JITA, HOME]).await;

    setup.log_in(ours, ARR, "Arr Glarks", A).await;
    pair.both_show("Arr's own card", &[JITA, A, HOME]).await;
    for shell in [ours, peer] {
        assert_eq!(view(shell).await.connections, vec![]);
    }
    setup.log_off(ours, ARR).await;
    pair.both_show("the card gone", &[JITA, HOME]).await;
    pair.shutdown().await;
}

/// D31. Arr is in Amarr, which is on the map without connections, and in
/// K-space a character shows no such system.
#[tokio::test]
async fn a_hidden_system_has_no_kills_and_no_kill_warnings() {
    let setup = Setup::new().await;
    let (shell, map) = setup.with_hidden_chain().await;
    shell.pin_system(map.clone(), AMARR).await.unwrap();
    shell.unpin_system(map.clone(), AMARR).await.unwrap();
    setup.log_in(&shell, ARR, "Arr Glarks", AMARR).await;
    let world = &setup.world;
    world.zkillboard.publish(world.kill(1, B, MINUTE));
    let number = (world.zkillboard).publish(world.kill(2, AMARR, MINUTE));
    world.read_past(&shell, number).await;
    let kills = shell.get_kills();
    assert_eq!((kills.systems, kills.warnings), (vec![], vec![]));

    shell.pin_system(map.clone(), A).await.unwrap();
    shell.pin_system(map, AMARR).await.unwrap();

    eventually("the kills and the warning", || async {
        let kills = shell.sink().last::<Kills>()?;
        let shown: Vec<u32> = kills.systems.iter().map(|s| s.system_id).collect();
        let warned: Vec<u32> = kills.warnings.iter().map(|w| w.system_id).collect();
        ((shown, warned) == (vec![AMARR, B], vec![AMARR])).then_some(())
    })
    .await;
    shell.shutdown().await;
}

/// D5.
#[tokio::test]
async fn a_hidden_location_shows_its_chain_on_its_own_installation_only() {
    let setup = Setup::new().await;
    let pair = setup.pair().await;
    setup.log_in(&pair.ours, ARR, "Arr Glarks", A).await;
    let all = [JITA, A, B, HOME];
    pair.both_show("the chain", &all).await;

    let hidden = PresenceShown {
        location: false,
        ship: ShipShown::WithName,
    };
    (pair.ours)
        .set_presence_shown(CharacterId(ARR), pair.map.clone(), hidden)
        .await
        .unwrap();

    waits_over(&pair.peer).await;
    shows(&pair.peer, "the chain gone", &[HOME]).await;
    assert_eq!(drawn(&view(&pair.ours).await), all);
    pair.shutdown().await;
}

/// D5.
#[tokio::test]
async fn a_stale_character_counts_and_one_whose_login_expired_does_not() {
    let setup = Setup::new().await;
    // Short-lived access tokens: a revoked login shows at the next poll.
    setup.time.sso.set_access_token_lifetime(30);
    let (shell, _) = setup.with_hidden_chain().await;
    setup.log_in(&shell, ARR, "Arr Glarks", A).await;
    let all = [JITA, A, B, HOME];
    shows(&shell, "the chain", &all).await;

    setup.time.sso.fail_next(ARR, 503, None);
    setup.pass(&shell, 5).await;
    let arr = &shell.get_presence().characters[0];
    assert!(arr.stale && arr.online, "ESI failed: {arr:?}");
    assert_eq!(drawn(&view(&shell).await), all);

    setup.time.sso.revoke(ARR);
    setup.pass(&shell, 65).await;
    let arr = &shell.get_presence().characters[0];
    assert!(arr.stale && arr.online, "as last seen: {arr:?}");
    waits_over(&shell).await;
    shows(&shell, "the chain gone", &[HOME]).await;
    shell.shutdown().await;
}

// Held jumps (D6).

#[tokio::test]
async fn a_character_moves_at_once_within_a_chain_that_only_it_anchors() {
    let setup = Setup::new().await;
    let time = &setup.time;
    let (shell, _) = setup.with_hidden_chain().await;
    time.start_log(ARR);
    time.log(ARR, "J105443");
    setup.log_in(&shell, ARR, "Arr Glarks", A).await;

    // It may be a respawn, so it is held.
    time.log(ARR, "Jita");
    setup.pass(&shell, 1).await;

    assert_eq!(is_in(&shell, ARR), Some(JITA));
    let shown = view(&shell).await;
    assert_eq!(drawn(&shown), [JITA, A, B, HOME]);
    assert_eq!(shown.connections.len(), 2, "still held");
    assert_eq!(shown.selected, Some(JITA));
    shell.shutdown().await;
}

/// Each jumps into a chain that would show only for the other one's new
/// place, or for its own.
#[tokio::test]
async fn a_held_jump_into_a_hidden_chain_waits_whatever_order_characters_are_in() {
    let setup = Setup::new().await;
    let time = &setup.time;
    let (shell, _) = setup.with_hidden_chain().await;
    for (id, name) in [(ARR, "Arr Glarks"), (BEE, "Bee")] {
        time.start_log(id);
        time.log(id, "J123555");
        time.log_in(&shell, id, name, HOME).await;
    }
    setup.pass(&shell, 5).await;

    time.log(ARR, "Jita");
    time.log(BEE, "Jita");
    setup.pass(&shell, 1).await;

    assert_eq!(
        (is_in(&shell, ARR), is_in(&shell, BEE)),
        (Some(HOME), Some(HOME))
    );
    assert_eq!(drawn(&view(&shell).await), [HOME]);

    time.sso
        .update_character(ARR, |arr| arr.solar_system_id = JITA);
    setup.pass(&shell, 6).await;

    // Arr's is settled, which maps it, so Bee's leads to a system showing.
    assert_eq!(
        (is_in(&shell, ARR), is_in(&shell, BEE)),
        (Some(JITA), Some(JITA))
    );
    assert_eq!(drawn(&view(&shell).await), [JITA, A, B, HOME]);
    shell.shutdown().await;
}

/// Nothing changes here but what a peer says of its character.
#[tokio::test]
async fn a_held_jump_is_shown_once_a_peers_character_shows_its_new_system() {
    let setup = Setup::new().await;
    let time = &setup.time;
    let pair = setup.pair().await;
    let scout = Timeline::new().await;
    let (_, tor) = watch::channel(TorStatus::Ready);
    let options = OpenOptions {
        network: Network {
            transport: Arc::new(setup.world.network.transport()),
            tor,
        },
        ..OpenOptions::default()
    };
    let bees = scout.open_with(options).await;
    let joined = bees.join_map(invite(&pair.ours, &pair.map).await);
    joined.await.unwrap();
    time.start_log(ARR);
    time.log(ARR, "J123555");
    setup.log_in(&pair.ours, ARR, "Arr Glarks", HOME).await;
    time.log(ARR, "Thera");
    setup.pass(&pair.ours, 1).await;
    let pasted = pair.ours.paste_scan(pair.map.clone(), None, SCAN.into());
    pasted.await.unwrap();
    let told = pair.ours.sink().last::<Notice>().unwrap();
    assert!(matches!(told, Notice::PasteWaiting { .. }), "{told:?}");
    assert_eq!(is_in(&pair.ours, ARR), Some(HOME));

    scout.log_in(&bees, BEE, "Bee", THERA).await;
    scout.run_to(&bees, 5).await;

    eventually("Arr to show in Thera", || async {
        let pushed = pair.ours.sink().last::<Presence>()?;
        let arr = pushed.characters.iter().find(|c| c.character_id.0 == ARR)?;
        (arr.system_id == Some(THERA)).then_some(())
    })
    .await;
    eventually("the scan in Thera", || async {
        let shown = view(&pair.ours).await;
        let thera = shown.systems.iter().find(|s| s.id == THERA)?;
        (thera.signatures.len() == 1).then_some(())
    })
    .await;
    bees.shutdown().await;
    pair.shutdown().await;
}

/// D47: a character that moves in a chain that shows anyway, or logs in
/// there, has nothing but `presence` pushed.
#[tokio::test]
async fn presence_that_changes_nothing_on_the_view_does_not_have_it_built_again() {
    let setup = Setup::new().await;
    let pair = setup.pair().await;
    let (ours, map) = (&pair.ours, &pair.map);
    ours.connect(map.clone(), HOME, A).await.unwrap();
    let all = [JITA, A, B, HOME];
    pair.both_show("the chain", &all).await;
    // Picked by hand here, so that the selection doesn't follow Arr.
    setup.log_in(ours, ARR, "Arr Glarks", HOME).await;
    setup.log_in(ours, BEE, "Bee", HOME).await;
    setup.log_off(ours, BEE).await;
    let bee_is = async |online: bool, system: u32| {
        for shell in [ours, &pair.peer] {
            eventually(&format!("Bee online: {online}, in {system}"), || async {
                let pushed = shell.sink().last::<Presence>()?;
                let bee = pushed.characters.iter().find(|c| c.character_id.0 == BEE);
                let there = bee.is_some_and(|b| b.online && b.system_id == Some(system));
                (there == online).then_some(())
            })
            .await;
        }
    };
    bee_is(false, HOME).await;
    // What was pushed for all that has come once a view with this label has.
    let label = async |text: &str| {
        let set = ours.set_label(map.clone(), JITA, Some(text.into()));
        set.await.unwrap();
        for shell in [ours, &pair.peer] {
            eventually(&format!("the label {text}"), || async {
                let pushed = shell.sink().last::<ActiveMapView>()?.map?;
                (label_of(&pushed).as_deref() == Some(text)).then_some(())
            })
            .await;
        }
    };
    label("before").await;
    for shell in [ours, &pair.peer] {
        settle(shell).await;
        shell.sink().clear();
    }

    // Bee's login to EVE and its logout, and between them its moves.
    setup
        .time
        .sso
        .update_character(BEE, |bee| bee.online = true);
    setup.pass(ours, 65).await;
    bee_is(true, HOME).await;
    setup.log_off(ours, BEE).await;
    bee_is(false, HOME).await;
    label("after").await;
    let no_view_was_built_before = |shell: &Shell<Recorder>, last: &str| {
        for pushed in shell.sink().all::<ActiveMapView>() {
            let label = label_of(&pushed.map.unwrap());
            assert_eq!(label.as_deref(), Some(last), "built for presence");
        }
    };
    no_view_was_built_before(ours, "after");
    no_view_was_built_before(&pair.peer, "after");

    // Over a connection the map has. Here the selection follows Bee, but the
    // peer shows only where it is.
    setup
        .time
        .sso
        .update_character(BEE, |bee| bee.online = true);
    setup.pass(ours, 65).await;
    bee_is(true, HOME).await;
    settle(&pair.peer).await;
    pair.peer.sink().clear();
    setup.fly(ours, BEE, A).await;
    bee_is(true, A).await;
    label("moved").await;
    no_view_was_built_before(&pair.peer, "moved");

    pair.shutdown().await;
}

fn label_of(view: &MapView) -> Option<String> {
    let card = view.systems.iter().find(|s| s.id == JITA)?;
    card.label.clone()
}
