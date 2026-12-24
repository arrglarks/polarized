//! How many jumps away systems are, over a map's open connections (spec
//! #382 §8.2), worked out from the map's state through `jumps_from`.

use std::collections::BTreeMap;

use polarized_core::{
    ActorId, ConnectionId, EolStage, Homes, MapDocument, MapId, MapName, MapState, MassState,
    SigId, SignatureKey, Size, SystemId, Timestamp, jumps_from,
};

const A: SystemId = SystemId(1);
const B: SystemId = SystemId(2);
const C: SystemId = SystemId(3);
const D: SystemId = SystemId(4);
const E: SystemId = SystemId(5);

/// A map with these connections, each first seen long ago.
fn map(links: &[(SystemId, SystemId)]) -> MapDocument {
    let name = MapName::new("Chain".into()).unwrap();
    let mut map = MapDocument::create(MapId([1; 16]), name, ActorId(vec![1; 16]));
    for &(a, b) in links {
        map.add_system(a, t()).unwrap();
        map.add_system(b, t()).unwrap();
        map.add_connection(a, b, t()).unwrap();
    }
    map
}

fn t() -> Timestamp {
    Timestamp::from_unix_millis(1_000)
}

fn id(a: SystemId, b: SystemId) -> ConnectionId {
    ConnectionId::new(a, b).unwrap()
}

/// The connection between `a` and `b` founded on a signature in `a`.
fn founded(a: SystemId, b: SystemId) -> ConnectionId {
    let founding = SignatureKey {
        system_id: a,
        sig_id: SigId::parse("ABC-123").unwrap(),
    };
    ConnectionId::founded(a, b, founding).unwrap()
}

fn state(map: &MapDocument) -> MapState {
    map.state().unwrap()
}

fn jumps(list: &[(SystemId, u32)]) -> BTreeMap<SystemId, u32> {
    list.iter().copied().collect()
}

#[test]
fn it_is_the_fewest_connections_from_the_system_which_is_itself_at_0() {
    // A - B - C - D, and A - E - D is shorter.
    let map = map(&[(A, B), (B, C), (C, D), (A, E), (E, D)]);

    let from_a = jumps_from(&state(&map), A);

    assert_eq!(from_a, jumps(&[(A, 0), (B, 1), (C, 2), (E, 1), (D, 2)]));
}

#[test]
fn a_loop_and_two_ways_to_a_system_are_walked_once() {
    let map = map(&[(A, B), (B, C), (C, A)]);
    assert_eq!(
        jumps_from(&state(&map), B),
        jumps(&[(A, 1), (B, 0), (C, 1)])
    );
}

#[test]
fn no_home_has_to_be_reached() {
    let mut map = map(&[(A, B), (C, D)]);
    map.set_homes(&Homes::new(A)).unwrap();
    assert_eq!(jumps_from(&state(&map), C), jumps(&[(C, 0), (D, 1)]));
}

#[test]
fn a_connection_in_any_life_mass_or_size_counts_and_so_does_an_import() {
    let mut map = map(&[(A, B), (B, C), (C, D), (D, E)]);
    map.report_eol(id(A, B), EolStage::Eol1h, t()).unwrap();
    map.report_mass(id(B, C), MassState::Critical, t()).unwrap();
    map.set_connection_size(id(C, D), Some(Size::S)).unwrap();
    let mut state = state(&map);
    let imported = state.connections.get_mut(&id(D, E)).unwrap();
    imported.source = Some("eve-scout/1".into());

    // All of them expired long ago, too.
    let from_a = jumps_from(&state, A);

    assert_eq!(from_a, jumps(&[(A, 0), (B, 1), (C, 2), (D, 3), (E, 4)]));
}

#[test]
fn a_collapsed_connection_leads_nowhere() {
    // A ~ C collapsed, so C is only reached through B.
    let mut map = map(&[(A, B), (B, C), (A, C), (C, D)]);
    map.mark_collapsed(id(A, C), t()).unwrap();
    map.mark_collapsed(id(C, D), t()).unwrap();
    assert_eq!(
        jumps_from(&state(&map), A),
        jumps(&[(A, 0), (B, 1), (C, 2)])
    );
}

#[test]
fn a_connection_shown_as_one_with_a_collapsed_entry_is_collapsed() {
    // The view merges a pair's bare entry with its only founded one, and
    // shows it collapsed if either is (ADR 0010).
    for (collapsed, open) in [(id(A, B), founded(A, B)), (founded(A, B), id(A, B))] {
        let mut map = map(&[(A, B)]);
        map.add_connection_by_id(founded(A, B), t()).unwrap();
        map.mark_collapsed(collapsed, t()).unwrap();
        assert_eq!(jumps_from(&state(&map), A), jumps(&[(A, 0)]), "{open}");
    }
}

#[test]
fn a_second_hole_between_two_systems_counts_when_the_first_collapsed() {
    let other = SignatureKey {
        system_id: A,
        sig_id: SigId::parse("XYZ-789").unwrap(),
    };
    let other = ConnectionId::founded(A, B, other).unwrap();
    let mut map = map(&[(A, B)]);
    map.add_connection_by_id(founded(A, B), t()).unwrap();
    map.add_connection_by_id(other, t()).unwrap();
    map.mark_collapsed(id(A, B), t()).unwrap();
    map.mark_collapsed(other, t()).unwrap();

    assert_eq!(jumps_from(&state(&map), A), jumps(&[(A, 0), (B, 1)]));
}

#[test]
fn removed_connections_and_systems_lead_nowhere() {
    let mut map = map(&[(A, B), (B, C), (A, D), (D, E)]);
    map.mark_connection_removed(id(B, C), t()).unwrap();
    map.mark_system_removed(D, t()).unwrap();
    assert_eq!(jumps_from(&state(&map), A), jumps(&[(A, 0), (B, 1)]));
}
