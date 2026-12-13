//! The gate step of gated maps (spec #185 §4, §6.1): before syncing, both
//! members show each other their gate characters, and a member with no
//! character in the access policy is refused.
//!
//! Each installation gets its own fake ESI and SSO (`FakeEsi`): the same
//! corporations, but its own reachability and clock.

mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use common::{
    Dirs, Kind, TestTransport, add_system, address, converge, name, systems, wait_for_peer,
};
use polarized_runtime::{
    AccessPolicy, AffiliationLookup, BoxFuture, CharacterAffiliation, GateReason, GateServices,
    GateTokenCheck, Installation, LookedUp, LookupUnreachable, Member, MemoryNetwork, PeerState,
    REDIAL_INTERVAL, RefusalReason, TokenRejected,
};

const CORP: u32 = 98_000_001;
const OTHER_CORP: u32 = 98_000_002;
const ALLIANCE: u32 = 99_000_001;

const ARR: u64 = 90_000_001;
const BEE: u64 = 90_000_002;
const OUTSIDER: u64 = 90_000_003;

fn policy() -> AccessPolicy {
    AccessPolicy::new(vec![CORP], vec![ALLIANCE]).unwrap()
}

#[derive(Default)]
struct World {
    /// Every character's corporation and alliance, as ESI has it.
    affiliations: BTreeMap<u64, (u32, Option<u32>)>,
    /// Characters whose gate login hands out a token with scopes.
    scoped: BTreeSet<u64>,
    esi_down: bool,
    /// How far this installation's wall clock is ahead of the real one.
    ahead: Duration,
    /// Lookups tried while ESI was down.
    failed_lookups: usize,
}

/// One installation's ESI and SSO. A gate token is `gate:<character>`, or
/// `scoped:<character>` for a token with scopes, which never verifies.
#[derive(Clone, Default)]
struct FakeEsi(Arc<Mutex<World>>);

impl FakeEsi {
    fn new() -> Self {
        let esi = Self::default();
        esi.set_affiliation(ARR, CORP, None);
        esi.set_affiliation(BEE, 98_000_009, Some(ALLIANCE));
        esi.set_affiliation(OUTSIDER, OTHER_CORP, None);
        esi
    }

    fn world(&self) -> std::sync::MutexGuard<'_, World> {
        self.0.lock().unwrap()
    }

    fn set_affiliation(&self, character: u64, corp: u32, alliance: Option<u32>) {
        self.world()
            .affiliations
            .insert(character, (corp, alliance));
    }

    fn set_esi_down(&self, down: bool) {
        self.world().esi_down = down;
    }

    fn set_scoped(&self, character: u64) {
        self.world().scoped.insert(character);
    }

    fn move_clock_ahead(&self, by: Duration) {
        self.world().ahead += by;
    }

    fn failed_lookups(&self) -> usize {
        self.world().failed_lookups
    }
}

impl AffiliationLookup for FakeEsi {
    fn look_up<'a>(
        &'a self,
        character_ids: &'a [u64],
        _now: SystemTime,
    ) -> BoxFuture<'a, Result<LookedUp, LookupUnreachable>> {
        Box::pin(async move {
            let mut world = self.world();
            if world.esi_down {
                world.failed_lookups += 1;
                return Err(LookupUnreachable);
            }
            let mut looked_up = LookedUp::default();
            for &id in character_ids {
                match world.affiliations.get(&id) {
                    Some(&(corporation_id, alliance_id)) => {
                        looked_up.found.push(CharacterAffiliation {
                            character_id: id,
                            corporation_id,
                            alliance_id,
                        });
                    }
                    None => looked_up.invalid.push(id),
                }
            }
            Ok(looked_up)
        })
    }
}

struct FakeChecker;

impl GateTokenCheck for FakeChecker {
    fn check<'a>(&'a self, token: &'a str) -> BoxFuture<'a, Result<u64, TokenRejected>> {
        Box::pin(async move {
            token
                .strip_prefix("gate:")
                .and_then(|id| id.parse().ok())
                .ok_or(TokenRejected::Bad)
        })
    }
}

impl GateServices for FakeEsi {
    fn own_token(&self, character_id: u64) -> BoxFuture<'_, Option<String>> {
        let scoped = self.world().scoped.contains(&character_id);
        Box::pin(async move {
            Some(if scoped {
                format!("scoped:{character_id}")
            } else {
                format!("gate:{character_id}")
            })
        })
    }

    fn token_checker(&self) -> Box<dyn GateTokenCheck> {
        Box::new(FakeChecker)
    }

    fn affiliations(&self) -> &dyn AffiliationLookup {
        self
    }

    fn now(&self) -> SystemTime {
        SystemTime::now() + self.world().ahead
    }
}

/// One installation on the test network, with its own fake ESI.
struct Node {
    installation: Installation,
    transport: TestTransport,
    esi: FakeEsi,
}

impl Node {
    async fn open(network: &MemoryNetwork, dirs: &Dirs, name: &str) -> Self {
        let transport = TestTransport::new(network);
        let esi = FakeEsi::new();
        let installation =
            Installation::open_with_gate(dirs.path(name), transport.clone(), esi.clone())
                .await
                .unwrap();
        Self {
            installation,
            transport,
            esi,
        }
    }
}

/// A creates a gated map with one system and ARR switched on; B opens.
async fn gated_map(network: &MemoryNetwork, dirs: &Dirs) -> (Node, Member, Node) {
    let a = Node::open(network, dirs, "a").await;
    let map_a = a
        .installation
        .create_gated_map_for(name("Chain"), policy(), &[ARR])
        .await
        .unwrap();
    add_system(&map_a, 31000001).await;
    let b = Node::open(network, dirs, "b").await;
    (a, map_a, b)
}

/// B joins A's map with `characters` switched on from the start.
async fn join(b: &Node, map_a: &Member, characters: &[u64]) -> Member {
    let invite = map_a.invite().await.unwrap();
    b.installation
        .join_switched_on(invite, characters)
        .await
        .unwrap()
}

fn refused(member: &Member, peer: &polarized_runtime::OnionAddr) -> Option<RefusalReason> {
    match member.peers().get(peer)?.state {
        PeerState::Refused(reason) => Some(reason),
        _ => None,
    }
}

/// The one peer `member` has heard from, once it has. (A joiner refused
/// before getting the map can't make an invite with its address.)
async fn only_peer(member: &Member) -> polarized_runtime::OnionAddr {
    common::eventually("a peer to show up", || async { member.peers().len() == 1 }).await;
    member.peers().into_keys().next().unwrap()
}

/// Waits until `member` has refused, or been refused by, `peer` for
/// `reason`.
async fn wait_for_refusal(
    member: &Member,
    peer: &polarized_runtime::OnionAddr,
    reason: RefusalReason,
) {
    common::eventually(&format!("{peer} to be refused: {reason:?}"), || async {
        refused(member, peer) == Some(reason)
    })
    .await;
}

#[tokio::test]
async fn two_members_whose_characters_pass_sync() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, b) = gated_map(&network, &dirs).await;
    // BEE passes on its alliance.
    let map_b = join(&b, &map_a, &[BEE]).await;
    converge(&[&map_a, &map_b]).await;
    assert_eq!(systems(&map_b).await, [31000001]);

    // Each now knows the other.
    let (addr_a, addr_b) = (address(&map_a).await, address(&map_b).await);
    assert!(map_a.known_peers().contains(&addr_b));
    assert!(map_b.known_peers().contains(&addr_a));
    a.installation.shutdown().await.unwrap();
    b.installation.shutdown().await.unwrap();
}

#[tokio::test]
async fn members_of_a_gated_map_pass_the_policy_on_and_resync_after_a_restart() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, b) = gated_map(&network, &dirs).await;
    assert_eq!(map_a.policy(), Some(&policy()));
    let invite = map_a.invite().await.unwrap();
    assert_eq!(invite.policy(), Some(&policy()));
    let map_b = join(&b, &map_a, &[BEE]).await;
    assert_eq!(map_b.policy(), Some(&policy()));
    converge(&[&map_a, &map_b]).await;
    assert_eq!(
        map_b.invite().await.unwrap().policy(),
        Some(&policy()),
        "a joiner copies the policy into its own invites"
    );

    // After a restart the policy and switches are still there, and the
    // members pass the gate and resync.
    let map_id = map_b.map_id();
    b.installation.shutdown().await.unwrap();
    let b = Node::open(&network, &dirs, "b").await;
    let map_b = b.installation.member(map_id).unwrap();
    assert_eq!(map_b.policy(), Some(&policy()));
    assert_eq!(map_b.switched_on(), [BEE]);
    add_system(&map_a, 31000002).await;
    converge(&[&map_a, &map_b]).await;
    assert_eq!(systems(&map_b).await, [31000001, 31000002]);
    a.installation.shutdown().await.unwrap();
    b.installation.shutdown().await.unwrap();
}

#[tokio::test]
async fn a_member_opened_without_gate_services_can_not_pass_the_gate() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, _) = gated_map(&network, &dirs).await;
    let b = common::Node::open(&network, &dirs, "plain").await;
    let invite = map_a.invite().await.unwrap();
    let map_b = b
        .installation
        .join_switched_on(invite, &[BEE])
        .await
        .unwrap();
    let addr_a = address(&map_a).await;
    // B can't check A's tokens, so it refuses A first.
    let unverifiable = RefusalReason::TheirCharactersRefused(GateReason::Unverifiable);
    wait_for_refusal(&map_b, &addr_a, unverifiable).await;
    a.installation.shutdown().await.unwrap();
    b.installation.shutdown().await.unwrap();
}

#[tokio::test]
async fn an_outsider_in_the_wrong_corp_is_refused_and_never_becomes_a_known_peer() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, b) = gated_map(&network, &dirs).await;
    let map_b = join(&b, &map_a, &[OUTSIDER]).await;
    let (addr_a, addr_b) = (address(&map_a).await, only_peer(&map_a).await);

    let not_allowed = GateReason::NotAllowed;
    wait_for_refusal(
        &map_b,
        &addr_a,
        RefusalReason::OurCharactersRefused(not_allowed),
    )
    .await;
    wait_for_refusal(
        &map_a,
        &addr_b,
        RefusalReason::TheirCharactersRefused(not_allowed),
    )
    .await;
    assert!(!map_a.known_peers().contains(&addr_b));
    assert!(map_b.state().await.is_err(), "the outsider got no map");

    // Before `Accept`, only the affiliation cache reaches the outsider's disk.
    let map_dir = fs::read_dir(dirs.path("b").join("maps"))
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    let mut files: Vec<String> = fs::read_dir(&map_dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    files.sort();
    assert_eq!(files, ["affiliations.json", "map.json"]);

    // A restarted member still doesn't know the outsider.
    a.installation.shutdown().await.unwrap();
    let a = Node::open(&network, &dirs, "a").await;
    let map_a = a.installation.member(map_a.map_id()).unwrap();
    assert!(!map_a.known_peers().contains(&addr_b));
    a.installation.shutdown().await.unwrap();
    b.installation.shutdown().await.unwrap();
}

#[tokio::test]
async fn a_scoped_token_is_refused_as_a_bad_token() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, b) = gated_map(&network, &dirs).await;
    b.esi.set_scoped(BEE);
    let map_b = join(&b, &map_a, &[BEE]).await;
    let (addr_a, addr_b) = (address(&map_a).await, only_peer(&map_a).await);

    let bad = GateReason::BadToken;
    wait_for_refusal(&map_b, &addr_a, RefusalReason::OurCharactersRefused(bad)).await;
    wait_for_refusal(&map_a, &addr_b, RefusalReason::TheirCharactersRefused(bad)).await;
    a.installation.shutdown().await.unwrap();
    b.installation.shutdown().await.unwrap();
}

#[tokio::test]
async fn a_member_passes_on_one_character_while_another_fails() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, b) = gated_map(&network, &dirs).await;
    let map_b = join(&b, &map_a, &[OUTSIDER, BEE]).await;
    converge(&[&map_a, &map_b]).await;
    a.installation.shutdown().await.unwrap();
    b.installation.shutdown().await.unwrap();
}

#[tokio::test]
async fn a_character_never_checked_is_unverifiable_while_esi_is_down() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, b) = gated_map(&network, &dirs).await;
    a.esi.set_esi_down(true);
    let map_b = join(&b, &map_a, &[BEE]).await;
    let (addr_a, addr_b) = (address(&map_a).await, only_peer(&map_a).await);

    let unverifiable = GateReason::Unverifiable;
    wait_for_refusal(
        &map_b,
        &addr_a,
        RefusalReason::OurCharactersRefused(unverifiable),
    )
    .await;
    wait_for_refusal(
        &map_a,
        &addr_b,
        RefusalReason::TheirCharactersRefused(unverifiable),
    )
    .await;
    assert!(a.esi.failed_lookups() > 0);
    a.installation.shutdown().await.unwrap();
    b.installation.shutdown().await.unwrap();
}

/// A and B have synced; then A's ESI goes down, A's clock moves `ahead`,
/// and the connection drops. Returns once B has dialed A again.
async fn reconnect_with_esi_down(dirs: &Dirs, ahead: Duration) -> (Node, Member, Node, Member) {
    let network = MemoryNetwork::new();
    let (a, map_a, b) = gated_map(&network, dirs).await;
    let map_b = join(&b, &map_a, &[BEE]).await;
    converge(&[&map_a, &map_b]).await;
    let addr_a = address(&map_a).await;
    wait_for_peer(&map_b, &addr_a, Kind::Connected).await;

    a.esi.set_esi_down(true);
    a.esi.move_clock_ahead(ahead);
    a.transport.cut();
    b.transport.cut();
    wait_for_peer(&map_b, &addr_a, Kind::Unreachable).await;
    tokio::time::sleep(REDIAL_INTERVAL + Duration::from_secs(1)).await;
    (a, map_a, b, map_b)
}

#[tokio::test(start_paused = true)]
async fn esi_down_within_the_grace_period_keeps_a_checked_character_passing() {
    // Stale (over 60 min), but checked under 24 h ago.
    let dirs = Dirs::new();
    let (a, map_a, b, map_b) =
        reconnect_with_esi_down(&dirs, Duration::from_secs(2 * 60 * 60)).await;
    let addr_a = address(&map_a).await;
    wait_for_peer(&map_b, &addr_a, Kind::Connected).await;
    assert!(a.esi.failed_lookups() > 0, "A asked ESI again");
    add_system(&map_a, 31000002).await;
    converge(&[&map_a, &map_b]).await;
    a.installation.shutdown().await.unwrap();
    b.installation.shutdown().await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn esi_down_past_the_grace_period_makes_a_character_unverifiable() {
    let dirs = Dirs::new();
    let (a, map_a, b, map_b) =
        reconnect_with_esi_down(&dirs, Duration::from_secs(25 * 60 * 60)).await;
    let addr_a = address(&map_a).await;
    let unverifiable = GateReason::Unverifiable;
    wait_for_refusal(
        &map_b,
        &addr_a,
        RefusalReason::OurCharactersRefused(unverifiable),
    )
    .await;
    a.installation.shutdown().await.unwrap();
    b.installation.shutdown().await.unwrap();
}
