//! Which chains show on a member's view, and why, worked out from the map and
//! who is online through `chains`.

use std::collections::BTreeSet;

use polarized_core::{
    ActorId, Chains, ConnectionId, Homes, MapDocument, MapId, MapName, Reason, SystemId, Timestamp,
    chains,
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

    fn removed(self, a: SystemId, b: SystemId) -> Self {
        let mut map = self.link(a, b);
        map.0.mark_connection_removed(id(a, b), t()).unwrap();
        map
    }

    /// Marks `s` removed, as a cascade removal does.
    fn off(mut self, s: SystemId) -> Self {
        self.0.mark_system_removed(s, t()).unwrap();
        self
    }

    /// Its chains with online characters in `online`.
    fn chains(&self, online: &[SystemId]) -> Chains {
        let online = online.iter().copied().collect();
        chains(&self.0.state().unwrap(), &online)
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
fn a_chain_is_what_connections_in_any_state_join() {
    let map = Map::new().home(H).link(H, A).collapsed(A, K).link(B, C);
    assert_eq!(
        all(&map.chains(&[])),
        [
            (vec![K, H, A], vec![Reason::Home, Reason::Connection]),
            (vec![B, C], vec![Reason::Connection]),
        ]
    );
}

#[test]
fn a_system_that_nothing_keeps_is_a_chain_that_does_not_show() {
    let chains = Map::new().home(H).system(A).chains(&[]);
    assert_eq!(
        all(&chains),
        [(vec![H], vec![Reason::Home]), (vec![A], vec![])]
    );
    assert!(chains.is_showing(H) && !chains.is_showing(A));
    assert!(!chains.is_showing(B), "it isn't on the map");
    assert_eq!(chains.showing().collect::<Vec<_>>(), [H]);
}

#[test]
fn a_pin_shows_a_system_without_connections() {
    let map = Map::new().pin(K);
    assert_eq!(all(&map.chains(&[])), [(vec![K], vec![Reason::Pin])]);
}

#[test]
fn a_removed_connection_joins_nothing_but_leaves_its_ends_as_islands() {
    let map = Map::new().link(H, A).removed(A, K);
    assert_eq!(
        all(&map.chains(&[])),
        [
            (vec![K], vec![Reason::Connection]),
            (vec![H, A], vec![Reason::Connection]),
        ]
    );
}

#[test]
fn a_removed_system_is_in_no_chain_and_links_nothing() {
    let map = Map::new().link(H, A).link(A, B).pin(A).off(A);
    let chains = map.chains(&[]);
    assert_eq!(
        all(&chains),
        [
            (vec![H], vec![Reason::Connection]),
            (vec![B], vec![Reason::Connection]),
        ]
    );
    assert!(!chains.is_showing(A), "its pin keeps it nowhere");
}

#[test]
fn a_home_shows_even_if_it_is_removed() {
    let map = Map::new().home(H).link(H, A).off(H);
    assert_eq!(
        all(&map.chains(&[])),
        [
            (vec![H], vec![Reason::Home]),
            (vec![A], vec![Reason::Connection]),
        ]
    );
}

#[test]
fn a_signed_home_that_has_not_reached_the_document_does_not_show() {
    let mut state = Map::new().link(A, B).0.state().unwrap();
    state.homes = Some(Homes::new(H));
    let without = chains(&state, &BTreeSet::new());
    assert_eq!(all(&without), [(vec![A, B], vec![Reason::Connection])]);
    assert!(chains(&state, &BTreeSet::from([H])).is_showing(H));
}

// Online characters (#607).

#[test]
fn a_character_in_j_space_shows_its_system_alone() {
    // A is on the map without connections, C is removed, and B and Thera
    // aren't in the map at all.
    let map = Map::new().home(H).system(A).link(C, K).pin(C).off(C);
    let chains = map.chains(&[A, B, C, THERA]);
    let alone = |s| (vec![s], vec![Reason::Character]);
    assert_eq!(
        all(&chains),
        [
            (vec![K], vec![Reason::Connection]),
            (vec![H], vec![Reason::Home]),
            alone(A),
            alone(B),
            alone(C),
            alone(THERA),
        ]
    );
    assert!([A, B, C, THERA].iter().all(|s| chains.is_showing(*s)));
}

#[test]
fn a_character_in_k_space_shows_nothing() {
    let chains = Map::new().system(K).chains(&[K, L]);
    assert_eq!(all(&chains), [(vec![K], vec![])]);
    assert!(!chains.is_showing(L));
}

#[test]
fn a_chain_has_every_reason_it_shows_for() {
    let map = Map::new().home(H).link(H, A).link(A, B).pin(B);
    let every = vec![
        Reason::Home,
        Reason::Pin,
        Reason::Character,
        Reason::Connection,
    ];
    assert_eq!(all(&map.chains(&[A])), [(vec![H, A, B], every)]);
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
