//! Which chains show on a member's view, and why, worked out from the map and
//! who is online through `chains`.

use std::collections::BTreeSet;

use polarized_core::{
    ActorId, Chains, ConnectionId, EolStage, Homes, Kept, MapDocument, MapId, MapName, OpenPanel,
    Reason, SystemId, Timestamp, anchored, chains,
};

// J-space, Thera included, but for K and L.
const H: SystemId = SystemId(31000001);
const A: SystemId = SystemId(31000002);
const B: SystemId = SystemId(31000003);
const C: SystemId = SystemId(31000004);
const THERA: SystemId = SystemId(31000005);
const K: SystemId = SystemId(30000142);
const L: SystemId = SystemId(30002187);

/// A map built step by step.
struct Map(MapDocument);

impl Map {
    fn new() -> Self {
        let name = MapName::new("Chain".into()).unwrap();
        Self(MapDocument::create(
            MapId([1; 16]),
            name,
            ActorId(vec![1; 16]),
        ))
    }

    fn system(mut self, s: SystemId) -> Self {
        self.0.add_system(s, t()).unwrap();
        self
    }

    fn home(self, s: SystemId) -> Self {
        let mut map = self.system(s);
        map.0.set_homes(&Homes::new(s)).unwrap();
        map
    }

    fn pin(self, s: SystemId) -> Self {
        let mut map = self.system(s);
        map.0.set_pinned(s, true).unwrap();
        map
    }

    fn link(self, a: SystemId, b: SystemId) -> Self {
        let mut map = self.system(a).system(b);
        map.0.add_connection(a, b, t()).unwrap();
        map
    }

    fn collapsed(self, a: SystemId, b: SystemId) -> Self {
        let mut map = self.link(a, b);
        map.0.mark_collapsed(id(a, b), t()).unwrap();
        map
    }

    /// Connects them by a hole that EOL (<1h) was reported on long ago.
    fn expired(self, a: SystemId, b: SystemId) -> Self {
        let mut map = self.link(a, b);
        map.0.report_eol(id(a, b), EolStage::Eol1h, t()).unwrap();
        map
    }

    fn removed(self, a: SystemId, b: SystemId) -> Self {
        let mut map = self.link(a, b);
        map.0.mark_connection_removed(id(a, b), t()).unwrap();
        map
    }

    /// Marks `s` removed: an old mark, from before chains were hidden.
    fn off(mut self, s: SystemId) -> Self {
        self.0.mark_system_removed(s, t()).unwrap();
        self
    }

    /// Its chains with online characters in `online`.
    fn chains(&self, online: &[SystemId]) -> Chains {
        let online = online.iter().copied().collect();
        chains(&self.0.state().unwrap(), &online)
    }

    /// The same with what `kept` keeps on the member's own view.
    fn kept(&self, online: &[SystemId], kept: &Kept) -> Chains {
        self.chains(online)
            .with_kept(&self.0.state().unwrap(), kept)
    }
}

fn t() -> Timestamp {
    Timestamp::from_unix_millis(1_000)
}

fn id(a: SystemId, b: SystemId) -> ConnectionId {
    ConnectionId::new(a, b).unwrap()
}

/// Every chain's systems and why it shows.
fn all(chains: &Chains) -> Vec<(Vec<SystemId>, Vec<Reason>)> {
    let listed = chains.iter().map(|chain| {
        let systems = chain.systems.iter().copied().collect();
        (systems, chain.reasons.iter().copied().collect())
    });
    listed.collect()
}

#[test]
fn a_home_anchors_everything_it_reaches_over_connections_in_any_state() {
    let map = Map::new()
        .home(H)
        .link(H, A)
        .collapsed(A, K)
        .expired(K, B)
        .link(C, L);
    assert_eq!(
        all(&map.chains(&[])),
        [(vec![K, H, A, B], vec![Reason::Home]), (vec![L, C], vec![]),]
    );
}

#[test]
fn a_pin_anchors_its_whole_chain() {
    let map = Map::new().link(A, B).link(B, K).pin(K);
    assert_eq!(all(&map.chains(&[])), [(vec![K, A, B], vec![Reason::Pin])]);
}

#[test]
fn a_character_anchors_its_whole_chain_from_j_space_and_from_k_space() {
    let map = Map::new().link(A, K).collapsed(K, B).link(C, L);
    let anchored = [
        (vec![K, A, B], vec![Reason::Character]),
        (vec![L, C], vec![]),
    ];
    assert_eq!(all(&map.chains(&[A])), anchored);
    assert_eq!(all(&map.chains(&[K])), anchored);
}

#[test]
fn a_chain_that_nothing_anchors_is_hidden() {
    let map = Map::new().home(H).link(A, B).system(K).system(C);
    let chains = map.chains(&[]);
    assert_eq!(
        all(&chains),
        [
            (vec![K], vec![]),
            (vec![H], vec![Reason::Home]),
            (vec![A, B], vec![]),
            (vec![C], vec![]),
        ]
    );
    assert!(chains.is_showing(H) && !chains.is_showing(A));
    assert!(!chains.is_showing(THERA), "it isn't on the map");
    assert_eq!(chains.showing().collect::<Vec<_>>(), [H]);
}

#[test]
fn a_chain_has_every_anchor_as_a_reason() {
    let map = Map::new().home(H).link(H, A).link(A, B).pin(B);
    let every = vec![Reason::Home, Reason::Pin, Reason::Character];
    assert_eq!(all(&map.chains(&[A])), [(vec![H, A, B], every)]);
}

#[test]
fn a_connection_to_a_chain_that_shows_shows_all_of_a_hidden_one() {
    let map = Map::new().home(H).link(A, B).link(B, K);
    assert!(!map.chains(&[]).is_showing(K));
    let map = map.link(H, A);
    assert_eq!(
        all(&map.chains(&[])),
        [(vec![K, H, A, B], vec![Reason::Home])]
    );
}

#[test]
fn a_removed_connection_joins_nothing() {
    let map = Map::new().home(H).removed(H, A).link(A, K);
    assert_eq!(
        all(&map.chains(&[])),
        [(vec![K, A], vec![]), (vec![H], vec![Reason::Home])]
    );
}

// Systems without connections (D3).

#[test]
fn a_home_and_a_pin_show_a_system_without_connections() {
    let map = Map::new().home(H).pin(K);
    assert_eq!(
        all(&map.chains(&[])),
        [(vec![K], vec![Reason::Pin]), (vec![H], vec![Reason::Home])]
    );
}

#[test]
fn a_character_shows_a_system_without_connections_only_in_j_space() {
    // K's only connection is removed, so it has none.
    let map = Map::new().system(A).system(THERA).removed(K, B);
    let chains = map.chains(&[A, THERA, K]);
    assert_eq!(
        all(&chains),
        [
            (vec![K], vec![]),
            (vec![A], vec![Reason::Character]),
            (vec![B], vec![]),
            (vec![THERA], vec![Reason::Character]),
        ]
    );
}

// Systems that aren't on the map (D4). Old marks are from before chains were
// hidden, when a removal took systems too.

#[test]
fn a_character_shows_a_system_off_the_map_alone_and_only_in_j_space() {
    // A is removed, and with it its connection to B and what lies beyond.
    // Neither C nor K is in the map at all, and L is removed.
    let map = Map::new().link(A, B).link(B, L).off(A).off(L);
    let chains = map.chains(&[A, C, K, L]);
    assert_eq!(
        all(&chains),
        [
            (vec![A], vec![Reason::Character]),
            (vec![B], vec![]),
            (vec![C], vec![Reason::Character]),
        ]
    );
    assert!(!chains.is_showing(K) && !chains.is_showing(L));
}

#[test]
fn a_pin_on_a_removed_system_anchors_nothing() {
    let map = Map::new().link(H, A).link(A, B).pin(A).off(A);
    let chains = map.chains(&[]);
    assert_eq!(all(&chains), [(vec![H], vec![]), (vec![B], vec![])]);
    assert!(!chains.is_showing(A));
}

#[test]
fn a_home_shows_even_if_it_is_removed_but_joins_nothing_then() {
    let map = Map::new().home(H).link(H, A).off(H);
    assert_eq!(
        all(&map.chains(&[])),
        [(vec![H], vec![Reason::Home]), (vec![A], vec![])]
    );
}

#[test]
fn a_signed_home_that_has_not_reached_the_document_does_not_show() {
    let mut state = Map::new().link(A, B).0.state().unwrap();
    state.homes = Some(Homes::new(H));
    let without = chains(&state, &BTreeSet::new());
    assert_eq!(all(&without), [(vec![A, B], vec![])]);
    assert!(chains(&state, &BTreeSet::from([H])).is_showing(H));
}

#[test]
fn a_character_keeps_its_j_space_system_whatever_the_map_says_of_it() {
    // What an edit in the system asks, as the map may have lost it by then.
    let map = Map::new().link(H, A).link(A, K).system(B).off(B);
    let chains = map.chains(&[A, B, C, K]);
    assert!([A, B, C].iter().all(|s| chains.is_kept_by_character(*s)));
    assert!(!chains.is_kept_by_character(K), "K-space");
    assert!(!chains.is_kept_by_character(H), "nobody is in it");
}

// The wait after a chain's last character left (D7).

/// A wait in each of these systems, to this time.
fn waits_in(waits: &[(SystemId, i64)]) -> Kept {
    let until = |millis| Timestamp::from_unix_millis(millis);
    Kept {
        waits: (waits.iter()).map(|(s, at)| (*s, until(*at))).collect(),
        ..Kept::default()
    }
}

fn waits(until: i64) -> Reason {
    Reason::Wait {
        until: Timestamp::from_unix_millis(until),
    }
}

#[test]
fn a_wait_keeps_the_whole_chain_of_its_system_and_the_last_to_end_counts() {
    let map = Map::new().link(A, B).link(B, K).link(C, L);
    let chains = map.kept(&[], &waits_in(&[(K, 5_000), (A, 7_000), (B, 6_000)]));
    assert_eq!(
        all(&chains),
        [(vec![K, A, B], vec![waits(7_000)]), (vec![L, C], vec![])]
    );
    assert!(chains.is_showing(A) && !chains.is_showing(C));
}

#[test]
fn a_wait_says_nothing_of_a_chain_with_an_anchor() {
    let map = Map::new().home(H).link(H, A).link(C, L);
    let chains = map.kept(&[L], &waits_in(&[(A, 5_000), (C, 5_000)]));
    assert_eq!(
        all(&chains),
        [
            (vec![L, C], vec![Reason::Character]),
            (vec![H, A], vec![Reason::Home]),
        ]
    );
}

#[test]
fn once_the_chain_is_cut_a_wait_keeps_only_the_piece_with_its_system() {
    let map = Map::new().link(A, B).removed(B, C).link(C, K);
    let chains = map.kept(&[], &waits_in(&[(K, 5_000)]));
    assert_eq!(
        all(&chains),
        [(vec![K, C], vec![waits(5_000)]), (vec![A, B], vec![])]
    );
}

#[test]
fn a_wait_shows_no_system_that_is_not_on_the_map() {
    let map = Map::new().link(A, B).off(A);
    let chains = map.kept(&[], &waits_in(&[(A, 5_000), (C, 5_000)]));
    assert_eq!(all(&chains), [(vec![B], vec![])]);
    assert!(!chains.is_showing(A) && !chains.is_showing(C));
}

// An open panel (D8).

fn panel(panel: OpenPanel) -> Kept {
    Kept {
        panel: Some(panel),
        ..Kept::default()
    }
}

#[test]
fn an_open_system_panel_keeps_the_whole_chain_of_its_system() {
    let map = Map::new().link(A, B).link(B, K).link(C, L).system(H);
    let chains = map.kept(&[], &panel(OpenPanel::System(A)));
    assert_eq!(
        all(&chains),
        [
            (vec![K, A, B], vec![Reason::Panel]),
            (vec![L, C], vec![]),
            (vec![H], vec![]),
        ]
    );
    let alone = map.kept(&[], &panel(OpenPanel::System(H)));
    assert!(alone.is_showing(H) && !alone.is_showing(A));
}

#[test]
fn an_open_connection_panel_keeps_the_chain_at_both_its_ends() {
    let map = Map::new().link(A, B).link(B, K).link(C, L);
    let chains = map.kept(&[], &panel(OpenPanel::Connection(id(B, K))));
    assert_eq!(
        all(&chains),
        [(vec![K, A, B], vec![Reason::Panel]), (vec![L, C], vec![]),]
    );
}

#[test]
fn a_connection_that_is_off_the_map_keeps_nothing_with_its_panel_open() {
    let open = panel(OpenPanel::Connection(id(A, B)));
    let nothing = [(vec![K, B], vec![]), (vec![A], vec![])];
    let map = Map::new().removed(A, B).link(B, K);
    assert_eq!(all(&map.kept(&[], &open)), nothing);
    // Nor does one that the map never had, or one with a removed end.
    let map = Map::new().system(A).link(B, K);
    assert_eq!(all(&map.kept(&[], &open)), nothing);
    let map = Map::new().link(A, B).link(B, K).off(A);
    assert_eq!(all(&map.kept(&[], &open)), [(vec![K, B], vec![])]);
}

#[test]
fn an_open_panel_says_nothing_of_a_chain_with_an_anchor() {
    let map = Map::new().home(H).link(H, A).link(C, L);
    let chains = map.kept(&[L], &panel(OpenPanel::System(A)));
    assert_eq!(
        all(&chains),
        [
            (vec![L, C], vec![Reason::Character]),
            (vec![H, A], vec![Reason::Home]),
        ]
    );
}

#[test]
fn an_open_panel_shows_no_system_that_is_not_on_the_map() {
    let map = Map::new().link(A, B).off(A);
    for system in [A, C] {
        let chains = map.kept(&[], &panel(OpenPanel::System(system)));
        assert_eq!(all(&chains), [(vec![B], vec![])]);
    }
}

/// D11.
#[test]
fn an_open_panel_is_named_before_the_wait() {
    let map = Map::new().link(A, B);
    let both = Kept {
        panel: Some(OpenPanel::System(A)),
        ..waits_in(&[(B, 5_000)])
    };
    let chains = map.kept(&[], &both);
    assert_eq!(
        all(&chains),
        [(vec![A, B], vec![Reason::Panel, waits(5_000)])]
    );
}

// A picked route (D9).

/// A route that goes through these systems.
fn route(systems: &[SystemId]) -> Kept {
    Kept {
        route: systems.iter().copied().collect(),
        ..Kept::default()
    }
}

#[test]
fn a_picked_route_keeps_every_chain_it_goes_through_whole() {
    let map = Map::new().home(H).link(A, B).link(B, K).link(C, L);
    let chains = map.kept(&[], &route(&[H, K, B, C, L]));
    assert_eq!(
        all(&chains),
        [
            (vec![K, A, B], vec![Reason::Route]),
            (vec![L, C], vec![Reason::Route]),
            (vec![H], vec![Reason::Home]),
        ]
    );
    let chains = map.kept(&[], &route(&[H, C, L]));
    assert!(chains.is_showing(C) && !chains.is_showing(A));
}

#[test]
fn a_picked_route_says_nothing_of_a_chain_with_an_anchor() {
    let map = Map::new().home(H).link(H, A).link(C, L);
    let chains = map.kept(&[L], &route(&[H, A, C, L]));
    assert_eq!(
        all(&chains),
        [
            (vec![L, C], vec![Reason::Character]),
            (vec![H, A], vec![Reason::Home]),
        ]
    );
}

/// It has no connection to check. So a route from Jita shows no lone Jita.
#[test]
fn a_picked_route_shows_no_system_without_connections_or_off_the_map() {
    let map = Map::new().system(K).link(A, B).off(A);
    let chains = map.kept(&[], &route(&[K, A, B, C]));
    assert_eq!(all(&chains), [(vec![K], vec![]), (vec![B], vec![])]);
    assert!(!chains.is_showing(A) && !chains.is_showing(C));
}

/// D11.
#[test]
fn a_picked_route_is_named_after_an_open_panel_and_before_the_wait() {
    let map = Map::new().link(A, B);
    let all_three = Kept {
        panel: Some(OpenPanel::System(A)),
        route: BTreeSet::from([A, B]),
        ..waits_in(&[(B, 5_000)])
    };
    let chains = map.kept(&[], &all_three);
    assert_eq!(
        all(&chains),
        [(vec![A, B], vec![Reason::Panel, Reason::Route, waits(5_000)])]
    );
}

// What an edit hides (D24): `before` it and after, for the same characters.

#[test]
fn a_cut_hides_what_lost_its_last_anchor() {
    let map = Map::new().home(H).link(H, A).link(A, B).link(B, K);
    let before = map.chains(&[]);
    let after = map.removed(H, A).chains(&[]);
    assert_eq!(after.hidden_since(&before), BTreeSet::from([A, B, K]));
}

#[test]
fn a_cut_hides_nothing_that_still_has_an_anchor() {
    let map = Map::new().home(H).link(H, A).link(A, B).pin(B);
    let before = map.chains(&[]);
    let after = map.removed(H, A).chains(&[]);
    assert_eq!(after.hidden_since(&before), BTreeSet::new());
}

#[test]
fn a_cut_hides_the_k_space_system_that_a_character_is_left_alone_in() {
    let map = Map::new().home(H).link(H, K);
    let before = map.chains(&[K]);
    let after = map.removed(H, K).chains(&[K]);
    assert_eq!(after.hidden_since(&before), BTreeSet::from([K]));
}

#[test]
fn a_cut_hides_what_only_this_member_still_saw() {
    let map = Map::new().link(A, B).link(B, C);
    let before = map.kept(&[], &waits_in(&[(A, 5_000)]));
    let after = map.removed(A, B).kept(&[], &waits_in(&[(A, 5_000)]));
    assert_eq!(after.hidden_since(&before), BTreeSet::from([B, C]));
}

#[test]
fn what_lost_its_last_anchor_counts_even_if_it_still_shows_here() {
    let map = Map::new().home(H).link(H, A).link(A, B);
    let before = map.chains(&[]);
    let after = map.removed(H, A).kept(&[], &waits_in(&[(B, 5_000)]));
    assert_eq!(after.hidden_since(&before), BTreeSet::from([A, B]));
}

#[test]
fn a_cut_in_a_hidden_chain_hides_nothing() {
    let map = Map::new().home(H).link(A, B);
    let before = map.chains(&[]);
    let after = map.removed(A, B).chains(&[]);
    assert_eq!(after.hidden_since(&before), BTreeSet::new());
}

#[test]
fn an_open_panel_keeps_all_of_what_an_edit_hid_or_only_some_of_it() {
    let open = panel(OpenPanel::System(B));
    let map = Map::new().home(H).link(H, A).link(A, B).link(H, C);
    let before = map.kept(&[], &open);
    let map = map.removed(H, A);
    let after = map.kept(&[], &open);
    let hidden = after.hidden_since(&before);
    assert_eq!(hidden, BTreeSet::from([A, B]));
    assert!(after.panel_keeps(&hidden));

    let after = map.removed(A, B).kept(&[], &open);
    let hidden = after.hidden_since(&before);
    assert_eq!(hidden, BTreeSet::from([A, B]));
    assert!(!after.panel_keeps(&hidden), "A has gone");
}

/// D24: the chain says itself why it still shows.
#[test]
fn what_only_a_picked_route_still_shows_counts_as_hidden() {
    let map = Map::new().home(H).link(H, A).link(A, B);
    let before = map.kept(&[], &route(&[H, A, B]));
    let after = map.removed(H, A).kept(&[], &route(&[A, B]));
    let hidden = after.hidden_since(&before);
    assert_eq!(hidden, BTreeSet::from([A, B]));
    assert!(after.is_showing(A) && !after.panel_keeps(&hidden));
}

// What counts for imports (D38): the anchors alone.

#[test]
fn whatever_anchors_a_chain_counts_for_imports_over_connections_in_any_state() {
    let map = Map::new()
        .home(H)
        .collapsed(H, A)
        .expired(A, K)
        .link(B, L)
        .link(C, THERA);
    let counting = |map: &Map, online: &[SystemId]| {
        let online = online.iter().copied().collect();
        Vec::from_iter(anchored(&map.0.state().unwrap(), &online))
    };
    assert_eq!(counting(&map, &[]), [K, H, A], "a home");
    assert_eq!(counting(&map, &[L]), [K, L, H, A, B], "a character");
    let map = map.pin(C);
    assert_eq!(counting(&map, &[]), [K, H, A, C, THERA], "a pin");
}

#[test]
fn a_lone_character_counts_for_imports_only_in_j_space() {
    // Neither is on the map.
    let state = Map::new().0.state().unwrap();
    assert_eq!(
        anchored(&state, &BTreeSet::from([THERA, K])),
        BTreeSet::from([THERA])
    );
}
