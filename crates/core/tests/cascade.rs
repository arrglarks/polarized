//! What a cascade removal takes (#84 §2), worked out from the map's state
//! through `cascade_removal`.

use std::collections::BTreeSet;

use polarized_core::{
    ActorId, CascadeError, ConnectionId, Homes, MapDocument, MapId, MapName, MapState, SigId,
    SignatureKey, SystemId, Timestamp, cascade_removal, cascade_removal_from,
};

const H: SystemId = SystemId(1);
const A: SystemId = SystemId(2);
const B: SystemId = SystemId(3);
const C: SystemId = SystemId(4);
const D: SystemId = SystemId(5);
const E: SystemId = SystemId(6);

/// A map built edge by edge, read back as its state.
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

    fn homes(mut self, homes: &[SystemId]) -> Self {
        let mut list = Homes::new(homes[0]);
        for &h in homes {
            self.0.add_system(h, t()).unwrap();
            list.add(h);
        }
        self.0.set_homes(&list).unwrap();
        self
    }

    fn link(mut self, a: SystemId, b: SystemId) -> Self {
        self.0.add_system(a, t()).unwrap();
        self.0.add_system(b, t()).unwrap();
        self.0.add_connection(a, b, t()).unwrap();
        self
    }

    fn collapsed(mut self, a: SystemId, b: SystemId) -> Self {
        self = self.link(a, b);
        self.0.mark_collapsed(id(a, b), t()).unwrap();
        self
    }

    fn removed(mut self, a: SystemId, b: SystemId) -> Self {
        self = self.link(a, b);
        self.0.mark_connection_removed(id(a, b), t()).unwrap();
        self
    }

    fn pin(mut self, s: SystemId) -> Self {
        self.0.add_system(s, t()).unwrap();
        self.0.set_pinned(s, true).unwrap();
        self
    }

    fn state(&self) -> MapState {
        self.0.state().unwrap()
    }
}

fn t() -> Timestamp {
    Timestamp::from_unix_millis(1_000)
}

fn id(a: SystemId, b: SystemId) -> ConnectionId {
    ConnectionId::new(a, b).unwrap()
}

fn systems(list: &[SystemId]) -> BTreeSet<SystemId> {
    list.iter().copied().collect()
}

fn connections(list: &[(SystemId, SystemId)]) -> BTreeSet<ConnectionId> {
    list.iter().map(|&(a, b)| id(a, b)).collect()
}

#[test]
fn it_takes_everything_beyond_the_connection_that_no_home_reaches() {
    // H - A - B - C, and B - D: removing A-B takes B, C and D.
    let map = Map::new()
        .homes(&[H])
        .link(H, A)
        .link(A, B)
        .link(B, C)
        .link(B, D);

    let cascade = cascade_removal(&map.state(), id(A, B), None).unwrap();

    assert_eq!(cascade.starts, connections(&[(A, B)]));
    assert_eq!(cascade.systems, systems(&[B, C, D]));
    assert_eq!(cascade.connections, connections(&[(A, B), (B, C), (B, D)]));
    assert!(cascade.lone_pins.is_empty());
}

#[test]
fn a_pin_survives_but_anchors_nothing_beyond_it() {
    // H - A - B - C with B pinned: removing A-B takes C, and B stays alone.
    let map = Map::new()
        .homes(&[H])
        .link(H, A)
        .link(A, B)
        .link(B, C)
        .pin(B);

    let cascade = cascade_removal(&map.state(), id(A, B), None).unwrap();

    assert_eq!(cascade.systems, systems(&[C]));
    assert_eq!(cascade.connections, connections(&[(A, B), (B, C)]));
    assert_eq!(cascade.lone_pins, systems(&[B]));
}

#[test]
fn a_pin_that_keeps_a_connection_is_not_alone() {
    // H - A - B, and B - H, with B pinned: B keeps its connection to the home.
    let map = Map::new()
        .homes(&[H])
        .link(H, A)
        .link(A, B)
        .link(B, H)
        .pin(B);

    let cascade = cascade_removal(&map.state(), id(A, B), None).unwrap();

    assert!(cascade.systems.is_empty());
    assert!(cascade.lone_pins.is_empty());
}

#[test]
fn collapsed_connections_are_walked_for_what_is_taken_but_not_for_survivors() {
    // H - A - B, B ~ C collapsed, B ~ H collapsed. Removing A-B: B only
    // reaches the home over a collapsed connection, so B and C go, and the
    // collapsed connection to the home goes with B.
    let map = Map::new()
        .homes(&[H])
        .link(H, A)
        .link(A, B)
        .collapsed(B, C)
        .collapsed(B, H);

    let cascade = cascade_removal(&map.state(), id(A, B), None).unwrap();

    assert_eq!(cascade.systems, systems(&[B, C]));
    assert_eq!(cascade.connections, connections(&[(A, B), (B, C), (B, H)]));
}

#[test]
fn a_loop_where_both_ends_survive_takes_only_the_connection() {
    // H - A, H - B, A - B: both ends still reach the home.
    let map = Map::new().homes(&[H]).link(H, A).link(H, B).link(A, B);

    let cascade = cascade_removal(&map.state(), id(A, B), None).unwrap();

    assert!(cascade.systems.is_empty());
    assert_eq!(cascade.connections, connections(&[(A, B)]));
    assert_eq!(cascade.surviving_ends, systems(&[A, B]));
}

#[test]
fn a_second_home_anchors_the_far_side() {
    // H - A - B - E, with E also a home: nothing beyond A-B goes.
    let map = Map::new().homes(&[H, E]).link(H, A).link(A, B).link(B, E);

    let cascade = cascade_removal(&map.state(), id(A, B), None).unwrap();

    assert!(cascade.systems.is_empty());
}

#[test]
fn with_no_home_reached_the_kept_end_is_the_anchor() {
    // A chain no home reaches: D - A - B - C, and a home elsewhere.
    let map = Map::new()
        .homes(&[H])
        .link(H, E)
        .link(D, A)
        .link(A, B)
        .link(B, C);
    let state = map.state();

    assert_eq!(
        cascade_removal(&state, id(A, B), None),
        Err(CascadeError::NoHomeReached { ends: [A, B] })
    );

    let keep_a = cascade_removal(&state, id(A, B), Some(A)).unwrap();
    assert_eq!(keep_a.systems, systems(&[B, C]));
    assert_eq!(keep_a.connections, connections(&[(A, B), (B, C)]));
    assert_eq!(keep_a.surviving_ends, systems(&[A]));

    let keep_b = cascade_removal(&state, id(A, B), Some(B)).unwrap();
    assert_eq!(keep_b.systems, systems(&[A, D]));
    assert_eq!(keep_b.connections, connections(&[(A, B), (A, D)]));
    assert_eq!(keep_b.surviving_ends, systems(&[B]));

    assert_eq!(
        cascade_removal(&state, id(A, B), Some(C)),
        Err(CascadeError::NotAnEnd {
            connection: id(A, B),
            system: C
        })
    );
}

#[test]
fn connections_already_removed_are_ignored() {
    // H - A - B - C, and H - C removed: C doesn't reach the home through it,
    // and the removed connection isn't taken again.
    let map = Map::new()
        .homes(&[H])
        .link(H, A)
        .link(A, B)
        .link(B, C)
        .removed(H, C);
    let state = map.state();

    let cascade = cascade_removal(&state, id(A, B), None).unwrap();
    assert_eq!(cascade.systems, systems(&[B, C]));
    assert_eq!(cascade.connections, connections(&[(A, B), (B, C)]));

    assert_eq!(
        cascade_removal(&state, id(H, C), None),
        Err(CascadeError::NotShown(id(H, C)))
    );
}

#[test]
fn several_starting_connections_take_together_what_none_takes_alone() {
    // H - A, A - B, A - C and B - C. Removing A-B alone leaves B reached
    // through C, and A-C alone leaves C reached through B; together they cut
    // both off.
    let map = Map::new()
        .homes(&[H])
        .link(H, A)
        .link(A, B)
        .link(A, C)
        .link(B, C);
    let state = map.state();
    for start in [id(A, B), id(A, C)] {
        assert!(
            cascade_removal(&state, start, Some(A))
                .unwrap()
                .systems
                .is_empty()
        );
    }

    let cascade = cascade_removal_from(&state, &connections(&[(A, B), (A, C)]), Some(A)).unwrap();

    assert_eq!(cascade.starts, connections(&[(A, B), (A, C)]));
    assert_eq!(cascade.systems, systems(&[B, C]));
    assert_eq!(cascade.connections, connections(&[(A, B), (A, C), (B, C)]));
    assert_eq!(cascade.surviving_ends, systems(&[A]));
}

#[test]
fn with_no_starting_connection_nothing_is_taken() {
    let map = Map::new().homes(&[H]).link(H, A);

    let cascade = cascade_removal_from(&map.state(), &BTreeSet::new(), Some(A)).unwrap();

    assert!(cascade.systems.is_empty());
    assert!(cascade.connections.is_empty());
}

#[test]
fn the_kept_end_must_be_an_end_of_every_starting_connection() {
    let map = Map::new().homes(&[H]).link(H, A).link(A, B).link(B, C);

    let refused = cascade_removal_from(&map.state(), &connections(&[(A, B), (B, C)]), Some(A));

    assert_eq!(
        refused,
        Err(CascadeError::NotAnEnd {
            connection: id(B, C),
            system: A
        })
    );
}

#[test]
fn a_hole_shown_as_one_is_removed_from_both_its_connections() {
    // H - A - B, with A-B also founded on A's sig ABC-123: they show as one
    // hole (ADR 0010), so removing either takes both.
    let mut map = Map::new().homes(&[H]).link(H, A).link(A, B);
    let sig = SignatureKey {
        system_id: A,
        sig_id: SigId::parse("ABC-123").unwrap(),
    };
    let founded = ConnectionId::founded(A, B, sig).unwrap();
    map.0.add_connection_by_id(founded, t()).unwrap();

    for start in [id(A, B), founded] {
        let cascade = cascade_removal(&map.state(), start, None).unwrap();
        assert_eq!(cascade.starts, BTreeSet::from([id(A, B), founded]));
        assert_eq!(cascade.systems, systems(&[B]));
        assert_eq!(cascade.connections, BTreeSet::from([id(A, B), founded]));
    }
}
