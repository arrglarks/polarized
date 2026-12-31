//! Joining with an invite to a gated map the installation is in already
//! (#706): its addresses go through the gate as any other, and one that was
//! dropped or refused keeps its wait.

use polarized_core::SigningPublicKey;
use polarized_runtime::{JoinOutcome, OnionAddr, PresenceShown, ShipShown};
use polarized_store::MapRecord;

use super::*;

/// An invite to `map` that lists `addresses`.
async fn listing(map: &Member, addresses: &[&OnionAddr]) -> Invite {
    let invite = map.invite().await.unwrap();
    let addresses = addresses.iter().map(|a| (*a).clone()).collect();
    let (map_id, secret) = (invite.map_id(), invite.secret().clone());
    Invite::new(map_id, secret, name("Another name"), addresses)
        .unwrap()
        .with_policy(policy())
        .with_owner_key(invite.owner_key().unwrap())
}

/// `node`, which is in the map already, joins with `invite`: how many
/// addresses that added.
async fn add_addresses(node: &Node, invite: Invite) -> usize {
    match node.installation.join(invite).await.unwrap().outcome {
        JoinOutcome::AddedAddresses(added) => added,
        JoinOutcome::NewMap => panic!("it was in the map already"),
    }
}

#[tokio::test(start_paused = true)]
async fn a_dropped_peer_in_a_second_invite_keeps_its_wait_on_both_sides() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, b, map_b) = dropped_pair(&network, &dirs).await;
    let dropped_at = tokio::time::Instant::now();
    let (addr_a, addr_b) = (address(&map_a).await, address(&map_b).await);
    let dials = || (a.transport.dials(), b.transport.dials());
    let before = dials();
    let (dropped, dropped_by) = (map_a.dropped_peers(), map_b.dropped_by());

    tokio::time::sleep(10 * MINUTE).await;
    let invite = listing(&map_a, &[&addr_a, &addr_b]).await;
    assert_eq!(add_addresses(&a, invite.clone()).await, 0);
    assert_eq!(add_addresses(&b, invite).await, 0);
    tokio::time::sleep_until(dropped_at + HOUR - MINUTE).await;
    assert_eq!(dials(), before);
    assert_eq!(map_a.dropped_peers(), dropped);
    assert_eq!(map_b.dropped_by(), dropped_by);
    tokio::time::sleep_until(dropped_at + HOUR + MINUTE).await;
    assert!(dials() > before);
    a.installation.shutdown().await.unwrap();
    b.installation.shutdown().await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn a_forgotten_peer_in_a_second_invite_keeps_its_wait() {
    #[derive(PartialEq)]
    enum Meanwhile {
        Nothing,
        ComputerSleeps,
        AclChanges,
    }
    use Meanwhile::*;
    for meanwhile in [Nothing, ComputerSleeps, AclChanges] {
        let network = MemoryNetwork::new();
        let dirs = Dirs::new();
        let (a, map_a, b) = gated_map(&network, &dirs).await;
        let map_b = join(&b, &map_a, &[BEE]).await;
        converge(&[&map_a, &map_b]).await;
        let addr_b = address(&map_b).await;
        // Or it would switch BEE off, and not answer any more.
        map_b.play_dishonest();
        map_a.sign_acl(true, vec![ARR]).await.unwrap();
        common::eventually("B to be forgotten", || async {
            map_a.known_peers().is_empty()
        })
        .await;
        // Only A dials from now on.
        b.transport.set_blocked(true);
        let forgotten_at = tokio::time::Instant::now();
        let before = a.transport.dials_to(&addr_b);
        let dials = || a.transport.dials_to(&addr_b) - before;

        assert_eq!(
            add_addresses(&a, listing(&map_a, &[&addr_b]).await).await,
            1
        );
        assert_eq!(map_a.known_peers(), std::slice::from_ref(&addr_b));
        tokio::time::sleep_until(forgotten_at + 10 * MINUTE).await;
        assert_eq!(dials(), 0);
        let slept = match meanwhile {
            Nothing => 0,
            ComputerSleeps => 10,
            AclChanges => {
                map_a.sign_acl(true, vec![ARR, BEE]).await.unwrap();
                wait_for_peer(&map_a, &addr_b, Kind::Connected).await;
                assert!(tokio::time::Instant::now() < forgotten_at + 12 * MINUTE);
                a.installation.shutdown().await.unwrap();
                b.installation.shutdown().await.unwrap();
                continue;
            }
        };
        a.installation.set_clock_ahead(i64::from(slept) * 60 * 1000);
        let due = forgotten_at + (60 - slept) * MINUTE;
        tokio::time::sleep_until(due - MINUTE).await;
        assert_eq!(dials(), 0);
        // Then it is refused once more, and forgotten.
        tokio::time::sleep_until(due + MINUTE).await;
        assert_eq!(dials(), 1);
        assert!(map_a.known_peers().is_empty());
        a.installation.shutdown().await.unwrap();
        b.installation.shutdown().await.unwrap();
    }
}

#[tokio::test(start_paused = true)]
async fn with_no_character_on_the_addresses_are_dialed_once_one_is_switched_on() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, b) = gated_map(&network, &dirs).await;
    let addr_a = address(&map_a).await;
    // Of a map that hasn't arrived yet.
    let gone = MemoryNetwork::address_of("gone");
    let map_b = join_through(&b, &map_a, &gone, &[]).await;
    settle().await;

    assert_eq!(
        add_addresses(&b, listing(&map_a, &[&addr_a]).await).await,
        1
    );
    tokio::time::sleep(ROLES_FETCH_INTERVAL - MINUTE).await;
    assert_eq!(b.transport.dials_to(&addr_a), 0);
    assert_eq!(map_b.known_peers(), [gone, addr_a.clone()]);

    map_b.set_switch(BEE, true).await.unwrap();
    wait_for_peer(&map_b, &addr_a, Kind::Connected).await;
    converge(&[&map_a, &map_b]).await;
    a.installation.shutdown().await.unwrap();
    b.installation.shutdown().await.unwrap();
}

/// `node` joins `map`'s map through an invite that lists only `through`.
async fn join_through(
    node: &Node,
    map: &Member,
    through: &OnionAddr,
    characters: &[u64],
) -> Member {
    let invite = listing(map, &[through]).await;
    let joined = node.installation.join_switched_on(invite, characters).await;
    joined.unwrap().member
}

#[tokio::test(start_paused = true)]
async fn an_added_address_still_has_to_pass_the_gate() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, outsider) = gated_map(&network, &dirs).await;
    outsider.esi.believe_outsiders();
    outsider.transport.set_blocked(true);
    let nobody = MemoryNetwork::address_of("nobody");
    let theirs = join_through(&outsider, &map_a, &nobody, &[OUTSIDER]).await;
    let addr = theirs.wait_for_onion_service().await.unwrap();

    assert_eq!(add_addresses(&a, listing(&map_a, &[&addr]).await).await, 1);
    let not_allowed = RefusalReason::TheirCharactersRefused(GateReason::NotAllowed);
    wait_for_refusal(&map_a, &addr, not_allowed).await;
    assert!(matches!(theirs.state().await, Err(MemberError::Read(_))));
    a.installation.shutdown().await.unwrap();
    outsider.installation.shutdown().await.unwrap();
}

/// What the closed installation `node` has in `map.json`.
fn record(dirs: &Dirs, node: &str) -> MapRecord {
    let mut record = None;
    common::edit_record(&dirs.path(node), |r| record = Some(r.clone()));
    record.unwrap()
}

#[tokio::test(start_paused = true)]
async fn the_signing_key_roles_and_switched_on_characters_stay_as_they_are() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, b) = gated_map(&network, &dirs).await;
    let map_b = join(&b, &map_a, &[BEE]).await;
    converge(&[&map_a, &map_b]).await;
    let hidden = PresenceShown {
        location: false,
        ship: ShipShown::Hidden,
    };
    map_b.set_presence_shown(BEE, hidden).await.unwrap();
    b.installation.shutdown().await.unwrap();
    let before = record(&dirs, "b");
    let b = Node::open_with(&network, &dirs, "b", b.esi.clone()).await;
    let map_b = b.installation.members().pop().unwrap();
    wait_for_peer(&map_b, &address(&map_a).await, Kind::Connected).await;
    let lookups = b.esi.lookups();

    // Not even one that couldn't be switched on is checked.
    let new = MemoryNetwork::address_of("new");
    let invite = listing(&map_a, &[&new]).await;
    let joined = (b.installation).join_switched_on(invite, &[CEE, OUTSIDER]);
    let outcome = joined.await.unwrap().outcome;
    assert_eq!(outcome, JoinOutcome::AddedAddresses(1));
    assert_eq!(map_b.switched_on(), [BEE]);
    assert_eq!(b.esi.lookups(), lookups);
    b.installation.shutdown().await.unwrap();
    let mut expected = before;
    assert!(expected.roles.is_some());
    expected.known_peers.push(new.as_str().to_owned());
    assert_eq!(record(&dirs, "b"), expected);
    a.installation.shutdown().await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn an_invite_with_another_policy_or_owner_key_is_refused() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, _b) = gated_map(&network, &dirs).await;
    let new = MemoryNetwork::address_of("new");
    let right = listing(&map_a, &[&new]).await;
    let ungated = || {
        let (id, secret) = (right.map_id(), right.secret().clone());
        Invite::new(id, secret, name("Chain"), vec![new.clone()]).unwrap()
    };
    let other_policy = AccessPolicy::new(vec![CORP], vec![]).unwrap();
    let other_owner = SigningPublicKey::from_bytes([1; 32]);
    settle().await;
    let before = map_json(&dirs, "a");
    for invite in [
        ungated(),
        ungated().with_policy(policy()),
        right.clone().with_policy(other_policy),
        right.clone().with_owner_key(other_owner),
    ] {
        let e = a.installation.join(invite).await.unwrap_err();
        assert!(matches!(e, JoinError::Mismatch), "{e:?}");
    }
    assert_eq!(map_json(&dirs, "a"), before);
    assert!(map_a.known_peers().is_empty());
    a.installation.shutdown().await.unwrap();
}
