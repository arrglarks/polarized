//! The gate step of gated maps (ADR 0014): before syncing, both
//! members show each other their gate characters, and a member with no
//! character in the access policy is refused. During the session,
//! tokens are renewed, characters switched on and off reach the peer, and
//! only a peer's passing characters are shown.
//!
//! Each installation gets its own fake ESI and SSO (`FakeEsi`): the same
//! corporations, but its own reachability and clock.

mod second_invites;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::common;
use crate::common::{
    Dirs, FakePeer, Kind, NoGates, PATIENCE, ScriptedFeed, add_system, address, converge,
    eventually, kill_at, listed, name, systems, wait_for_peer,
};
use polarized_core::{EditError, SystemId, Timestamp};
use polarized_net::{Invite, OnlineEntry, PeerMsg, Presence};
use polarized_runtime::{
    AFFILIATION_FRESH_FOR, AccessPolicy, AclEdit, AffiliationLookup, BoxFuture,
    CharacterAffiliation, CharacterPresence, CreateMapError, FeedTurns, GateReason, GateServices,
    GateTokenCheck, HomesRefused, IDLE_TIMEOUT, Installation, JoinError, LoginsUnreadable,
    LookedUp, LookupUnreachable, MAX_GATE_CHARACTERS, MapDestinationsRefused, Member, MemberError,
    MemoryNetwork, OffReason, Offline, OwnToken, PeerState, REDIAL_INTERVAL, ROLES_FETCH_INTERVAL,
    RecheckTiming, RefusalReason, Reported, SignError, Status, SwitchError, TokenRejected, Verdict,
    VerifiedToken,
};
use tokio::sync::Barrier;

const CORP: u32 = 98_000_001;
const OTHER_CORP: u32 = 98_000_002;
const ALLIANCE: u32 = 99_000_001;

const ARR: u64 = 90_000_001;
const BEE: u64 = 90_000_002;
const OUTSIDER: u64 = 90_000_003;
/// BEE's alt, in the allowed corporation.
const CEE: u64 = 90_000_004;
/// BEE's other alt, outside the policy.
const DEE: u64 = 90_000_005;

/// How long the fake SSO's gate tokens last, as EVE SSO's do.
const TOKEN_LIFETIME: Duration = Duration::from_secs(20 * 60);
/// How long past its `exp` a token is still accepted.
const SKEW: Duration = Duration::from_secs(60);

fn policy() -> AccessPolicy {
    AccessPolicy::new(vec![CORP], vec![ALLIANCE]).unwrap()
}

struct World {
    /// Every character's corporation and alliance, as ESI has it.
    affiliations: BTreeMap<u64, (u32, Option<u32>)>,
    /// Characters whose login hands out a gate token with location scopes.
    scoped: BTreeSet<u64>,
    /// Characters whose login hands out no gate tokens, though it is there.
    no_tokens: BTreeSet<u64>,
    /// Characters with no login that gives gate tokens.
    unprovable: BTreeSet<u64>,
    /// The keychain with the logins can't be read.
    keychain_locked: bool,
    /// Characters ESI leaves out of its answers, neither found nor invalid.
    left_out: BTreeSet<u64>,
    esi_down: bool,
    /// The wall clock when this fake was made, and tokio's clock then: the
    /// wall clock moves on with tokio's, so paused tests move it too.
    started: (SystemTime, tokio::time::Instant),
    /// How far this installation's wall clock is ahead of that.
    ahead: Duration,
    /// Lookups tried while ESI was down.
    failed_lookups: usize,
    /// Lookups ESI answered.
    lookups: usize,
    /// While set, lookups wait for a permit from it before answering.
    stall: Option<Arc<tokio::sync::Semaphore>>,
    /// Lookups that started waiting on `stall`.
    stalled_lookups: usize,
    /// How often the installation re-checks its gated maps.
    timing: RecheckTiming,
}

/// One installation's ESI and SSO. A gate token is
/// `gate:<character>:<exp>`, with `exp` in Unix seconds, or `scoped:…` for
/// a token with location scopes, which never verifies.
#[derive(Clone)]
struct FakeEsi(Arc<Mutex<World>>);

impl FakeEsi {
    fn new() -> Self {
        let esi = Self(Arc::new(Mutex::new(World {
            affiliations: BTreeMap::new(),
            scoped: BTreeSet::new(),
            no_tokens: BTreeSet::new(),
            unprovable: BTreeSet::new(),
            keychain_locked: false,
            left_out: BTreeSet::new(),
            esi_down: false,
            started: (SystemTime::now(), tokio::time::Instant::now()),
            ahead: Duration::ZERO,
            failed_lookups: 0,
            lookups: 0,
            stall: None,
            stalled_lookups: 0,
            timing: RecheckTiming::default(),
        })));
        esi.set_affiliation(ARR, CORP, None);
        esi.set_affiliation(BEE, 98_000_009, Some(ALLIANCE));
        esi.set_affiliation(OUTSIDER, OTHER_CORP, None);
        esi.set_affiliation(CEE, CORP, None);
        esi.set_affiliation(DEE, OTHER_CORP, None);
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

    /// This installation finds OUTSIDER and DEE in the allowed corporation,
    /// so its own check lets them be switched on; its peers' don't.
    fn believe_outsiders(&self) {
        self.set_affiliation(OUTSIDER, CORP, None);
        self.set_affiliation(DEE, CORP, None);
    }

    /// `character`'s login stops handing out gate tokens, as while EVE SSO
    /// can't be reached.
    fn stop_tokens(&self, character: u64) {
        self.world().no_tokens.insert(character);
    }

    /// `character`'s login hands out gate tokens again.
    fn resume_tokens(&self, character: u64) {
        self.world().no_tokens.remove(&character);
    }

    fn move_clock_ahead(&self, by: Duration) {
        self.world().ahead += by;
    }

    /// Lookups wait from now on, until the semaphore returned gets permits.
    fn stall_lookups(&self) -> Arc<tokio::sync::Semaphore> {
        let stall = Arc::new(tokio::sync::Semaphore::new(0));
        self.world().stall = Some(stall.clone());
        stall
    }

    fn stalled_lookups(&self) -> usize {
        self.world().stalled_lookups
    }

    fn failed_lookups(&self) -> usize {
        self.world().failed_lookups
    }

    fn lookups(&self) -> usize {
        self.world().lookups
    }

    fn wall_clock(&self) -> SystemTime {
        let world = self.world();
        let (wall, tokio) = world.started;
        wall + tokio.elapsed() + world.ahead
    }
}

impl AffiliationLookup for FakeEsi {
    fn look_up<'a>(
        &'a self,
        character_ids: &'a [u64],
        _now: SystemTime,
    ) -> BoxFuture<'a, Result<LookedUp, LookupUnreachable>> {
        Box::pin(async move {
            let stall = {
                let mut world = self.world();
                world.stalled_lookups += usize::from(world.stall.is_some());
                world.stall.clone()
            };
            if let Some(stall) = stall {
                let _permit = stall.acquire().await;
            }
            let mut world = self.world();
            if world.esi_down {
                world.failed_lookups += 1;
                return Err(LookupUnreachable);
            }
            world.lookups += 1;
            let mut looked_up = LookedUp::default();
            for &id in character_ids {
                if world.left_out.contains(&id) {
                    continue;
                }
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

/// Checks tokens by this installation's clock: one past `exp` and the
/// skew fails, as with EVE SSO.
struct FakeChecker(FakeEsi);

impl GateTokenCheck for FakeChecker {
    fn check<'a>(&'a self, token: &'a str) -> BoxFuture<'a, Result<VerifiedToken, TokenRejected>> {
        Box::pin(async move {
            let (id, exp) = token
                .strip_prefix("gate:")
                .and_then(|rest| rest.split_once(':'))
                .ok_or(TokenRejected::Bad)?;
            let character_id = id.parse().map_err(|_| TokenRejected::Bad)?;
            let exp: u64 = exp.parse().map_err(|_| TokenRejected::Bad)?;
            let expires_at = UNIX_EPOCH + Duration::from_secs(exp);
            if expires_at + SKEW < self.0.wall_clock() {
                return Err(TokenRejected::Bad);
            }
            Ok(VerifiedToken {
                character_id,
                expires_at,
            })
        })
    }
}

impl GateServices for FakeEsi {
    fn own_token(&self, character_id: u64) -> BoxFuture<'_, Option<OwnToken>> {
        let world = self.world();
        let scoped = world.scoped.contains(&character_id);
        let gone =
            world.no_tokens.contains(&character_id) || world.unprovable.contains(&character_id);
        drop(world);
        let expires_at = self.wall_clock() + TOKEN_LIFETIME;
        let exp = expires_at.duration_since(UNIX_EPOCH).unwrap().as_secs();
        Box::pin(async move {
            if gone {
                return None;
            }
            let kind = if scoped { "scoped" } else { "gate" };
            Some(OwnToken {
                token: format!("{kind}:{character_id}:{exp}"),
                expires_at: UNIX_EPOCH + Duration::from_secs(exp),
            })
        })
    }

    fn can_prove(&self, character_id: u64) -> BoxFuture<'_, Result<bool, LoginsUnreadable>> {
        let world = self.world();
        let has = if world.keychain_locked {
            Err(LoginsUnreadable("the keychain is locked".into()))
        } else {
            Ok(!world.unprovable.contains(&character_id))
        };
        Box::pin(async move { has })
    }

    fn token_checker(&self) -> Box<dyn GateTokenCheck> {
        Box::new(FakeChecker(self.clone()))
    }

    fn affiliations(&self) -> &dyn AffiliationLookup {
        self
    }

    fn now(&self) -> SystemTime {
        self.wall_clock()
    }

    fn recheck_timing(&self) -> RecheckTiming {
        self.world().timing
    }
}

/// One installation on the test network, with its own fake ESI.
struct Node {
    node: common::Node,
    esi: FakeEsi,
}

impl std::ops::Deref for Node {
    type Target = common::Node;

    fn deref(&self) -> &common::Node {
        &self.node
    }
}

impl Node {
    async fn open(network: &MemoryNetwork, dirs: &Dirs, name: &str) -> Self {
        Self::open_with(network, dirs, name, FakeEsi::new()).await
    }

    /// Opens an installation with `esi`, such as the one it had before a
    /// restart.
    async fn open_with(network: &MemoryNetwork, dirs: &Dirs, name: &str, esi: FakeEsi) -> Self {
        let node = common::Node::open_gated(network, dirs, name, esi.clone()).await;
        Self { node, esi }
    }
}

/// The one map's `map.json` in installation `node`'s
/// directory.
fn map_json(dirs: &Dirs, node: &str) -> String {
    let maps = dirs.path(node).join("maps");
    let mut dirs = fs::read_dir(maps).unwrap();
    let map_dir = dirs.next().unwrap().unwrap().path();
    assert!(dirs.next().is_none(), "one map");
    fs::read_to_string(map_dir.join("map.json")).unwrap()
}

/// Makes every save of the one map's `map.json` in installation `node`'s
/// data directory fail, until the returned directory is removed. It has the
/// name of the temp file the store writes first. Unlike a read-only folder,
/// this stops root too, which the tests run as in `scripts/e2e-linux.sh`.
#[cfg(unix)]
fn block_map_json(dirs: &Dirs, node: &str) -> std::path::PathBuf {
    let maps = dirs.path(node).join("maps");
    let map_dir = fs::read_dir(maps).unwrap().next().unwrap().unwrap().path();
    let blocker = map_dir.join("map.json.tmp");
    fs::create_dir(&blocker).unwrap();
    blocker
}

/// A creates a gated map with one system and ARR switched on; B opens.
async fn gated_map(network: &MemoryNetwork, dirs: &Dirs) -> (Node, Member, Node) {
    gated_map_with(network, dirs, FakeEsi::new(), FakeEsi::new()).await
}

/// As [`gated_map`], with each installation's own fake ESI.
async fn gated_map_with(
    network: &MemoryNetwork,
    dirs: &Dirs,
    esi_a: FakeEsi,
    esi_b: FakeEsi,
) -> (Node, Member, Node) {
    let a = Node::open_with(network, dirs, "a", esi_a).await;
    let map_a = a
        .installation
        .create_gated_map_for(name("Chain"), policy(), &[ARR])
        .await
        .unwrap();
    add_system(&map_a, 31000001).await;
    let b = Node::open_with(network, dirs, "b", esi_b).await;
    (a, map_a, b)
}

/// B joins A's map with `characters` switched on from the start.
async fn join(b: &Node, map_a: &Member, characters: &[u64]) -> Member {
    let invite = map_a.invite().await.unwrap();
    b.installation
        .join_switched_on(invite, characters)
        .await
        .unwrap()
        .member
}

/// The next of a member's own characters its `status` says was switched off,
/// why, and whether it was the last one on.
async fn next_switched_off(
    status: &mut tokio::sync::broadcast::Receiver<Status>,
) -> (u64, OffReason, bool) {
    let off = common::next_matching(status, "a character to be switched off", |s| {
        matches!(s, Status::CharacterSwitchedOff { .. })
    })
    .await;
    let Status::CharacterSwitchedOff {
        character_id,
        why,
        last,
    } = off
    else {
        unreachable!()
    };
    (character_id, why, last)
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
async fn a_slow_disk_does_not_hold_back_the_address_of_a_gated_map_whose_service_is_up() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let a = Node::open(&network, &dirs, "a").await;
    let service = Arc::new(Barrier::new(2));
    a.transport.gate_next_listen(service.clone());
    let map_a = a
        .installation
        .create_gated_map_for(name("Chain"), policy(), &[ARR])
        .await
        .unwrap();

    let stall = map_a.stall_files().await;
    service.wait().await;
    let addr = tokio::time::timeout(PATIENCE, map_a.wait_for_onion_service())
        .await
        .expect("the address, though the disk is busy")
        .unwrap();

    drop(stall);
    assert_eq!(address(&map_a).await, addr);
    a.installation.shutdown().await.unwrap();
}

#[tokio::test]
async fn a_member_opened_without_gate_services_can_not_pass_the_gate() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, b) = gated_map(&network, &dirs).await;
    // Joining needs them, so B loses them after that.
    b.transport.set_blocked(true);
    let map_id = join(&b, &map_a, &[BEE]).await.map_id();
    b.installation.shutdown().await.unwrap();
    let b = common::Node::open(&network, &dirs, "b").await;
    let map_b = b.installation.member(map_id).unwrap();
    assert_eq!(map_b.switched_on(), [BEE]);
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
    b.esi.believe_outsiders();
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

#[tokio::test(start_paused = true)]
async fn refusing_an_outsider_again_and_again_writes_nothing_to_the_map_record() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, b) = gated_map(&network, &dirs).await;
    b.esi.believe_outsiders();
    let map_b = join(&b, &map_a, &[OUTSIDER]).await;
    let addr_b = only_peer(&map_a).await;
    let refusal = RefusalReason::TheirCharactersRefused(GateReason::NotAllowed);
    wait_for_refusal(&map_a, &addr_b, refusal).await;
    // The first handshake may keep B's signed snapshots (ADR 0018: they
    // come before the gate tokens); later ones bring nothing new.
    let before = map_json(&dirs, "a");
    let dials = b.transport.dials();
    // B dials a peer that refused it as not allowed about hourly.
    tokio::time::sleep(Duration::from_secs(2 * 60 * 60 + 60)).await;

    assert!(b.transport.dials() > dials, "B dialed A again");
    assert_eq!(map_json(&dirs, "a"), before);
    drop(map_b);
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
    b.esi.believe_outsiders();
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

/// A and B have synced; then A's ESI goes down, both clocks move `ahead`
/// (B's too, or A would see B's tokens as long expired), and the
/// connection drops. Returns once B has dialed A again.
async fn reconnect_with_esi_down(dirs: &Dirs, ahead: Duration) -> (Node, Member, Node, Member) {
    let network = MemoryNetwork::new();
    let (a, map_a, b) = gated_map(&network, dirs).await;
    let map_b = join(&b, &map_a, &[BEE]).await;
    converge(&[&map_a, &map_b]).await;
    let addr_a = address(&map_a).await;
    wait_for_peer(&map_b, &addr_a, Kind::Connected).await;

    a.esi.set_esi_down(true);
    a.esi.move_clock_ahead(ahead);
    b.esi.move_clock_ahead(ahead);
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

// The re-check (ADR 0014).

/// Long enough for one re-check: every cached check has gone stale.
const ONE_RECHECK: Duration = Duration::from_secs(AFFILIATION_FRESH_FOR.as_secs() + 60);

fn pilot(id: u64, online: bool) -> CharacterPresence {
    CharacterPresence {
        character_id: id,
        name: format!("Pilot {id}"),
        online,
        system: Reported::Unknown,
        ship: Reported::Unknown,
    }
}

/// Whether `member` shows a peer's character `id`, and if it is online.
fn seen(member: &Member, id: u64) -> Option<bool> {
    member
        .presence()
        .borrow()
        .iter()
        .find(|p| p.character.character_id == id)
        .map(|p| p.character.online)
}

/// Moves each node's wall clock, and tokio's paused clock, on by one
/// re-check.
async fn wait_one_recheck(nodes: &[&Node]) {
    for node in nodes {
        node.esi.move_clock_ahead(ONE_RECHECK);
    }
    tokio::time::sleep(ONE_RECHECK).await;
}

#[tokio::test(start_paused = true)]
async fn a_character_that_leaves_the_allowed_corps_is_dropped_within_one_recheck_while_its_alt_keeps_the_peer()
 {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, b) = gated_map(&network, &dirs).await;
    let map_b = join(&b, &map_a, &[BEE, CEE]).await;
    converge(&[&map_a, &map_b]).await;
    let (addr_a, addr_b) = (address(&map_a).await, address(&map_b).await);
    map_b.set_presence(vec![pilot(BEE, false), pilot(CEE, false)]);
    common::eventually("A to show both of B's characters", || async {
        seen(&map_a, BEE).is_some() && seen(&map_a, CEE).is_some()
    })
    .await;

    // BEE leaves for a corporation outside the policy.
    a.esi.set_affiliation(BEE, OTHER_CORP, None);
    wait_one_recheck(&[&a, &b]).await;
    common::eventually("A to stop showing BEE", || async {
        seen(&map_a, BEE).is_none()
    })
    .await;
    assert!(seen(&map_a, CEE).is_some(), "CEE still passes");
    // A new snapshot from B doesn't bring BEE back.
    map_b.set_presence(vec![pilot(BEE, true), pilot(CEE, true)]);
    common::eventually("A to hear B's new snapshot", || async {
        seen(&map_a, CEE) == Some(true)
    })
    .await;
    assert_eq!(seen(&map_a, BEE), None);

    // The session carries on.
    assert!(common::peer_is(&map_a, &addr_b, Kind::Connected));
    assert!(common::peer_is(&map_b, &addr_a, Kind::Connected));
    add_system(&map_a, 31000002).await;
    converge(&[&map_a, &map_b]).await;
    a.installation.shutdown().await.unwrap();
    b.installation.shutdown().await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn a_peer_whose_last_character_leaves_is_dropped_with_gate_drop() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, b) = gated_map(&network, &dirs).await;
    let map_b = join(&b, &map_a, &[BEE]).await;
    converge(&[&map_a, &map_b]).await;
    let (addr_a, addr_b) = (address(&map_a).await, address(&map_b).await);
    map_b.set_presence(vec![pilot(BEE, false)]);
    common::eventually("A to show BEE", || async { seen(&map_a, BEE).is_some() }).await;
    let mut status_a = map_a.status();

    a.esi.set_affiliation(BEE, OTHER_CORP, None);
    wait_one_recheck(&[&a, &b]).await;
    let not_allowed = GateReason::NotAllowed;
    let dropped = common::next_matching(&mut status_a, "B to be dropped", |s| {
        matches!(s, Status::PeerDropped { .. })
    })
    .await;
    assert_eq!(
        dropped,
        Status::PeerDropped {
            peer: addr_b.clone(),
            reason: not_allowed
        }
    );
    // B hears why: `GateDrop(NotAllowed)`.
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
    assert_eq!(seen(&map_a, BEE), None, "B's presence is gone");

    // Nothing from B gets in any more.
    add_system(&map_b, 31000003).await;
    tokio::time::sleep(REDIAL_INTERVAL * 2).await;
    assert_eq!(systems(&map_a).await, [31000001]);
    assert!(refused(&map_a, &addr_b).is_some());
    a.installation.shutdown().await.unwrap();
    b.installation.shutdown().await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn a_members_own_character_that_leaves_is_switched_off_on_the_recheck() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, b) = gated_map(&network, &dirs).await;
    let map_b = join(&b, &map_a, &[BEE, CEE]).await;
    converge(&[&map_a, &map_b]).await;
    let mut status_b = map_b.status();

    // B's own lookup finds BEE has left; A's ESI hasn't caught up yet.
    b.esi.set_affiliation(BEE, OTHER_CORP, None);
    wait_one_recheck(&[&b]).await;
    assert_eq!(
        next_switched_off(&mut status_b).await,
        (BEE, OffReason::NotAllowed, false)
    );
    assert_eq!(map_b.switched_on(), [CEE]);

    // Then the last one.
    b.esi.set_affiliation(CEE, OTHER_CORP, None);
    wait_one_recheck(&[&b]).await;
    assert_eq!(
        next_switched_off(&mut status_b).await,
        (CEE, OffReason::NotAllowed, true)
    );
    assert!(map_b.switched_on().is_empty());
    a.installation.shutdown().await.unwrap();
    b.installation.shutdown().await.unwrap();
}

/// A short re-check interval, as the end-to-end tests ask for.
const SHORT_RECHECK: Duration = Duration::from_secs(30);
/// Within this, two of them have ended.
const TWO_SHORT_RECHECKS: Duration = Duration::from_secs(70);

/// A and B share a gated map, B with BEE switched on, both re-checking on
/// `timing`; B's presence shows on A.
async fn bee_on_a_gated_map(
    network: &MemoryNetwork,
    dirs: &Dirs,
    timing: RecheckTiming,
) -> (Node, Member, Node, Member) {
    let esi = || {
        let esi = FakeEsi::new();
        esi.world().timing = timing;
        esi
    };
    let (a, map_a, b) = gated_map_with(network, dirs, esi(), esi()).await;
    let map_b = join(&b, &map_a, &[BEE]).await;
    converge(&[&map_a, &map_b]).await;
    map_b.set_presence(vec![pilot(BEE, false)]);
    common::eventually("A to show BEE", || async { seen(&map_a, BEE).is_some() }).await;
    (a, map_a, b, map_b)
}

/// The first `PeerDropped` on `status` within `within`, if any.
async fn dropped_within(
    status: &mut tokio::sync::broadcast::Receiver<Status>,
    within: Duration,
) -> Option<Status> {
    use tokio::sync::broadcast::error::RecvError;
    let wait = async {
        loop {
            match status.recv().await {
                Ok(s @ Status::PeerDropped { .. }) => return s,
                Ok(_) | Err(RecvError::Lagged(_)) => {}
                Err(RecvError::Closed) => panic!("status closed"),
            }
        }
    };
    tokio::time::timeout(within, wait).await.ok()
}

#[tokio::test(start_paused = true)]
async fn with_a_fixed_recheck_interval_a_character_that_leaves_is_dropped_within_it() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, b, map_b) =
        bee_on_a_gated_map(&network, &dirs, RecheckTiming::Every(SHORT_RECHECK)).await;
    let addr_b = address(&map_b).await;
    let mut status_a = map_a.status();

    // Only the fake ESI changes: no wall clock is moved on.
    a.esi.set_affiliation(BEE, OTHER_CORP, None);
    let dropped = dropped_within(&mut status_a, SHORT_RECHECK + Duration::from_secs(5)).await;

    assert_eq!(
        dropped,
        Some(Status::PeerDropped {
            peer: addr_b,
            reason: GateReason::NotAllowed
        })
    );
    a.installation.shutdown().await.unwrap();
    b.installation.shutdown().await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn without_a_fixed_recheck_interval_a_character_that_leaves_waits_for_the_hourly_recheck() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, b, _map_b) = bee_on_a_gated_map(&network, &dirs, RecheckTiming::default()).await;
    let mut status_a = map_a.status();

    a.esi.set_affiliation(BEE, OTHER_CORP, None);
    let dropped = dropped_within(&mut status_a, Duration::from_secs(10 * 60)).await;

    assert_eq!(dropped, None, "not re-checked before the hour is up");
    assert!(seen(&map_a, BEE).is_some());
    a.installation.shutdown().await.unwrap();
    b.installation.shutdown().await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn with_a_fixed_recheck_interval_a_recheck_that_cant_reach_esi_is_retried_on_it() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, _map_a, b, _map_b) =
        bee_on_a_gated_map(&network, &dirs, RecheckTiming::Every(SHORT_RECHECK)).await;

    a.esi.set_esi_down(true);
    // A re-check fails within one interval, and is retried an interval later.
    tokio::time::sleep(SHORT_RECHECK * 2 + Duration::from_secs(5)).await;

    assert!(
        a.esi.failed_lookups() >= 2,
        "{} failed lookups",
        a.esi.failed_lookups()
    );
    a.installation.shutdown().await.unwrap();
    b.installation.shutdown().await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn esi_down_on_a_recheck_within_the_grace_period_keeps_the_peer_and_says_so() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, b) = gated_map(&network, &dirs).await;
    let map_b = join(&b, &map_a, &[BEE]).await;
    converge(&[&map_a, &map_b]).await;
    let addr_b = address(&map_b).await;
    let mut status_a = map_a.status();

    a.esi.set_esi_down(true);
    wait_one_recheck(&[&a, &b]).await;
    let reported = common::next_matching(&mut status_a, "the grace notice", |s| {
        matches!(s, Status::EsiUnreachableInGrace { .. })
    })
    .await;
    // (A's own ARR was never checked: it was switched on at creation.)
    assert_eq!(
        reported,
        Status::EsiUnreachableInGrace {
            characters: vec![BEE]
        }
    );
    assert!(a.esi.failed_lookups() > 0);
    assert!(common::peer_is(&map_a, &addr_b, Kind::Connected));
    a.installation.shutdown().await.unwrap();
    b.installation.shutdown().await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn switching_off_the_last_character_disconnects_and_switching_one_on_reconnects() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, b) = gated_map(&network, &dirs).await;
    let map_b = join(&b, &map_a, &[BEE]).await;
    converge(&[&map_a, &map_b]).await;
    let (addr_a, addr_b) = (address(&map_a).await, address(&map_b).await);

    // As the app does when BEE has left the allowed corps (ADR 0014).
    map_b.set_switch(BEE, false).await.unwrap();
    wait_for_peer(&map_b, &addr_a, Kind::Unreachable).await;
    wait_for_peer(&map_a, &addr_b, Kind::Unreachable).await;
    // B neither redials A nor lets A back in, and keeps its copy.
    add_system(&map_a, 31000002).await;
    tokio::time::sleep(REDIAL_INTERVAL * 3).await;
    assert!(common::peer_is(&map_b, &addr_a, Kind::Unreachable));
    assert!(common::peer_is(&map_a, &addr_b, Kind::Unreachable));
    assert_eq!(systems(&map_b).await, [31000001]);

    // A character switched on again: B dials at once.
    map_b.set_switch(CEE, true).await.unwrap();
    wait_for_peer(&map_b, &addr_a, Kind::Connected).await;
    converge(&[&map_a, &map_b]).await;
    a.installation.shutdown().await.unwrap();
    b.installation.shutdown().await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn a_joiner_with_no_character_switched_on_does_not_dial_until_one_is() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, b) = gated_map(&network, &dirs).await;
    let map_b = join(&b, &map_a, &[]).await;
    let addr_a = address(&map_a).await;

    tokio::time::sleep(REDIAL_INTERVAL * 3).await;
    assert!(map_a.peers().is_empty(), "A never heard from B");
    assert_eq!(refused(&map_b, &addr_a), None);

    map_b.set_switch(BEE, true).await.unwrap();
    wait_for_peer(&map_b, &addr_a, Kind::Connected).await;
    converge(&[&map_a, &map_b]).await;
    a.installation.shutdown().await.unwrap();
    b.installation.shutdown().await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn a_member_that_starts_with_no_character_switched_on_neither_dials_nor_accepts_until_one_is()
{
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, b, map_b) = connected(&network, &dirs, &[BEE]).await;
    let (addr_a, addr_b) = (address(&map_a).await, address(&map_b).await);
    map_b.set_switch(BEE, false).await.unwrap();
    wait_for_peer(&map_a, &addr_b, Kind::Unreachable).await;

    // B restarts with no character switched on; A keeps dialing it.
    let map_id = map_b.map_id();
    b.installation.shutdown().await.unwrap();
    let b = Node::open(&network, &dirs, "b").await;
    let map_b = b.installation.member(map_id).unwrap();
    assert!(map_b.switched_on().is_empty());
    add_system(&map_a, 31000002).await;
    tokio::time::sleep(REDIAL_INTERVAL * 3).await;
    // No handshake got as far as the gate step either way.
    assert!(common::peer_is(&map_a, &addr_b, Kind::Unreachable));
    assert_eq!(refused(&map_b, &addr_a), None);
    assert_eq!(systems(&map_b).await, [31000001]);

    map_b.set_switch(CEE, true).await.unwrap();
    wait_for_peer(&map_b, &addr_a, Kind::Connected).await;
    converge(&[&map_a, &map_b]).await;
    a.installation.shutdown().await.unwrap();
    b.installation.shutdown().await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn a_member_none_of_whose_characters_gets_a_gate_token_says_so_and_syncs_once_one_does() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, b) = gated_map(&network, &dirs).await;
    // As when BEE's login is revoked or EVE SSO can't be reached.
    b.esi.stop_tokens(BEE);
    let map_b = join(&b, &map_a, &[BEE]).await;
    let addr_a = address(&map_a).await;

    wait_for_refusal(&map_b, &addr_a, RefusalReason::NoGateToken).await;
    // A was never shown an empty set of tokens, so it refused nobody.
    tokio::time::sleep(REDIAL_INTERVAL * 2).await;
    assert_eq!(refused(&map_b, &addr_a), Some(RefusalReason::NoGateToken));
    assert!(
        map_a
            .peers()
            .values()
            .all(|p| !matches!(p.state, PeerState::Refused(_))),
        "{:?}",
        map_a.peers()
    );

    b.esi.resume_tokens(BEE);
    wait_for_peer(&map_b, &addr_a, Kind::Connected).await;
    converge(&[&map_a, &map_b]).await;
    a.installation.shutdown().await.unwrap();
    b.installation.shutdown().await.unwrap();
}

// Gate tokens during the session (ADR 0014).

/// One of a member's characters, online, as its presence.
fn online(character_id: u64) -> CharacterPresence {
    CharacterPresence {
        character_id,
        name: format!("pilot {character_id}"),
        online: true,
        system: Reported::Unknown,
        ship: Reported::Unknown,
    }
}

/// The characters `member` shows of its peers.
fn shown(member: &Member) -> Vec<u64> {
    member
        .presence()
        .borrow()
        .iter()
        .map(|c| c.character.character_id)
        .collect()
}

async fn wait_until_shown(member: &Member, characters: &[u64]) {
    eventually(&format!("{characters:?} to be shown"), || async {
        shown(member) == characters
    })
    .await;
}

/// Whether the status stream said a peer disconnected or was refused.
fn lost_a_peer(status: &mut tokio::sync::broadcast::Receiver<Status>) -> bool {
    let mut lost = false;
    while let Ok(event) = status.try_recv() {
        if let Status::Peer { state, .. } = event
            && state != PeerState::Connected
        {
            lost = true;
        }
    }
    lost
}

/// A and B are connected in a gated map, B with `characters` switched on.
async fn connected(
    network: &MemoryNetwork,
    dirs: &Dirs,
    characters: &[u64],
) -> (Node, Member, Node, Member) {
    let (a, map_a, b) = gated_map(network, dirs).await;
    b.esi.believe_outsiders();
    let map_b = join(&b, &map_a, characters).await;
    converge(&[&map_a, &map_b]).await;
    let addr_b = address(&map_b).await;
    wait_for_peer(&map_a, &addr_b, Kind::Connected).await;
    (a, map_a, b, map_b)
}

#[tokio::test(start_paused = true)]
async fn a_session_outlives_several_token_lifetimes() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, b, map_b) = connected(&network, &dirs, &[BEE]).await;
    map_b.set_presence(vec![online(BEE)]);
    wait_until_shown(&map_a, &[BEE]).await;
    let mut status_a = map_a.status();
    let mut status_b = map_b.status();

    tokio::time::sleep(TOKEN_LIFETIME * 5).await;
    assert!(!lost_a_peer(&mut status_a), "A kept B");
    assert!(!lost_a_peer(&mut status_b), "B kept A");
    assert_eq!(shown(&map_a), [BEE]);
    add_system(&map_b, 31000002).await;
    converge(&[&map_a, &map_b]).await;
    a.installation.shutdown().await.unwrap();
    b.installation.shutdown().await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn presence_is_shown_only_for_a_peers_passing_characters() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, b, map_b) = connected(&network, &dirs, &[BEE, OUTSIDER]).await;
    // CEE isn't switched on, and OUTSIDER failed the gate.
    map_b.set_presence(vec![online(BEE), online(OUTSIDER), online(CEE)]);
    wait_until_shown(&map_a, &[BEE]).await;
    a.installation.shutdown().await.unwrap();
    b.installation.shutdown().await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn a_character_switched_on_and_off_mid_session_reaches_the_peer() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, b, map_b) = connected(&network, &dirs, &[BEE]).await;
    map_b.set_presence(vec![online(BEE), online(CEE)]);
    wait_until_shown(&map_a, &[BEE]).await;
    let mut status_a = map_a.status();

    map_b.set_switch(CEE, true).await.unwrap();
    wait_until_shown(&map_a, &[BEE, CEE]).await;

    map_b.set_switch(CEE, false).await.unwrap();
    wait_until_shown(&map_a, &[BEE]).await;
    assert!(!lost_a_peer(&mut status_a), "without reconnecting");

    // A character that fails the policy is checked, and never shown.
    map_b.set_presence(vec![online(BEE), online(OUTSIDER)]);
    map_b.set_switch(OUTSIDER, true).await.unwrap();
    tokio::time::sleep(Duration::from_secs(5)).await;
    assert_eq!(shown(&map_a), [BEE]);
    assert!(!lost_a_peer(&mut status_a));
    a.installation.shutdown().await.unwrap();
    b.installation.shutdown().await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn a_lapsed_token_drops_its_character_and_then_the_peer() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, b, map_b) = connected(&network, &dirs, &[BEE, CEE]).await;
    map_b.set_presence(vec![online(BEE), online(CEE)]);
    wait_until_shown(&map_a, &[BEE, CEE]).await;
    let mut status_a = map_a.status();

    // CEE's token isn't renewed: it lapses past `exp` and the skew.
    b.esi.stop_tokens(CEE);
    tokio::time::sleep(TOKEN_LIFETIME - Duration::from_secs(5)).await;
    assert_eq!(shown(&map_a), [BEE, CEE], "not before it lapses");
    tokio::time::sleep(SKEW + Duration::from_secs(10)).await;
    assert_eq!(shown(&map_a), [BEE]);
    assert!(!lost_a_peer(&mut status_a), "B still has BEE");

    // Then BEE's too: B has no passing character left.
    b.esi.stop_tokens(BEE);
    tokio::time::sleep(TOKEN_LIFETIME + SKEW).await;
    let addr_b = address(&map_b).await;
    // Reported as a drop, as a re-check's drop is. (A's redials since then
    // fail without a gate refusal: B has no token to show.)
    let dropped = common::next_matching(&mut status_a, "B to be dropped", |s| {
        matches!(s, Status::PeerDropped { .. })
    })
    .await;
    assert_eq!(
        dropped,
        Status::PeerDropped {
            peer: addr_b.clone(),
            reason: GateReason::BadToken,
        }
    );
    a.installation.shutdown().await.unwrap();
    b.installation.shutdown().await.unwrap();
}

#[tokio::test]
async fn switching_on_more_characters_than_a_gated_map_allows_is_refused() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let a = Node::open(&network, &dirs, "a").await;
    let ids: Vec<u64> = (1..=MAX_GATE_CHARACTERS as u64)
        .map(|i| 91_000_000 + i)
        .collect();
    let gated = a
        .installation
        .create_gated_map_for(name("Gated"), policy(), &ids)
        .await
        .unwrap();
    let one_more = 92_000_000;
    a.esi.set_affiliation(one_more, CORP, None);

    let refused = gated.set_switch(one_more, true).await;
    assert!(
        matches!(
            refused,
            Err(SwitchError::TooManyCharacters {
                max: MAX_GATE_CHARACTERS
            })
        ),
        "{refused:?}"
    );
    assert!(!gated.is_switched_on(one_more));
    // One already on can be switched on again, and once one is off, another
    // can go on.
    gated.set_switch(ids[0], true).await.unwrap();
    gated.set_switch(ids[0], false).await.unwrap();
    gated.set_switch(one_more, true).await.unwrap();
    // A gated map can't be created with too many either.
    let too_many: Vec<u64> = (0..=MAX_GATE_CHARACTERS as u64).collect();
    let created = a
        .installation
        .create_gated_map_for(name("Too many"), policy(), &too_many)
        .await;
    assert!(
        matches!(created, Err(CreateMapError::TooManyCharacters { .. })),
        "{:?}",
        created.err()
    );
    // An ungated map has no such limit.
    let ungated = a.installation.create_map(name("Open")).await.unwrap();
    for id in too_many {
        ungated.set_switch(id, true).await.unwrap();
    }
    a.installation.shutdown().await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn a_character_switched_on_while_esi_is_down_is_checked_again_before_its_token_is_renewed() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, b, map_b) = connected(&network, &dirs, &[BEE]).await;
    map_b.set_presence(vec![online(BEE), online(CEE)]);
    wait_until_shown(&map_a, &[BEE]).await;

    // A has never checked CEE, and can't now.
    a.esi.set_esi_down(true);
    map_b.set_switch(CEE, true).await.unwrap();
    eventually("A to try CEE", || async { a.esi.failed_lookups() > 0 }).await;
    let addr_b = address(&map_b).await;
    eventually("CEE to show as unverifiable", || async {
        map_a.peer_gate_characters()[&addr_b]
            .get(&CEE)
            .is_some_and(|c| c.verdict == Verdict::Unverifiable)
    })
    .await;
    a.esi.set_esi_down(false);

    // Checked again within minutes (ESI's retry, 5 min), not only when B
    // renews CEE's token near the end of its 20 minutes.
    tokio::time::sleep(Duration::from_secs(6 * 60)).await;
    assert_eq!(shown(&map_a), [BEE, CEE]);
    a.installation.shutdown().await.unwrap();
    b.installation.shutdown().await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn a_slow_lookup_of_a_character_switched_on_mid_session_holds_up_nothing_else() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, b, map_b) = connected(&network, &dirs, &[BEE]).await;
    map_b.set_presence(vec![online(BEE), online(CEE)]);
    wait_until_shown(&map_a, &[BEE]).await;
    let mut status_a = map_a.status();

    // A's lookup of CEE hangs.
    let release = a.esi.stall_lookups();
    map_b.set_switch(CEE, true).await.unwrap();
    eventually("A to look CEE up", || async {
        a.esi.stalled_lookups() == 1
    })
    .await;

    // Meanwhile the session syncs, and A's cache answers from fresh entries.
    add_system(&map_b, 31000002).await;
    tokio::time::timeout(Duration::from_secs(5), converge(&[&map_a, &map_b]))
        .await
        .expect("sync goes on during the lookup");
    let now = a.esi.wall_clock();
    let checked = tokio::time::timeout(
        Duration::from_secs(1),
        map_a.check_affiliations(&a.esi, &[BEE], now),
    )
    .await
    .expect("the cache isn't held during the lookup")
    .unwrap()
    .unwrap();
    assert!(checked.contains_key(&BEE));

    // The lookup's answer is applied when it comes.
    release.add_permits(10);
    wait_until_shown(&map_a, &[BEE, CEE]).await;
    assert!(!lost_a_peer(&mut status_a));
    a.installation.shutdown().await.unwrap();
    b.installation.shutdown().await.unwrap();
}

/// A and B are connected, B with BEE and DEE switched on. B switched CEE on
/// and off again while A's lookup of CEE hangs, then DEE off too, and A has
/// taken both `GateForget`s (#451). The lookup is answered once the
/// semaphore gets permits.
async fn switched_off_during_its_lookup(
    network: &MemoryNetwork,
    dirs: &Dirs,
) -> (Node, Member, Node, Member, Arc<tokio::sync::Semaphore>) {
    let (a, map_a, b, map_b) = connected(network, dirs, &[BEE, DEE]).await;
    let addr_b = address(&map_b).await;
    assert_eq!(
        verdicts_of(&map_a, &addr_b),
        [(BEE, Verdict::Passes), (DEE, Verdict::NotAllowed)]
    );
    let release = a.esi.stall_lookups();
    map_b.set_switch(CEE, true).await.unwrap();
    eventually("A to look CEE up", || async {
        a.esi.stalled_lookups() == 1
    })
    .await;
    map_b.set_switch(CEE, false).await.unwrap();
    // DEE's `GateForget` comes after CEE's, and shows once it is taken.
    map_b.set_switch(DEE, false).await.unwrap();
    eventually("A to stop showing DEE", || async {
        verdicts_of(&map_a, &addr_b) == [(BEE, Verdict::Passes)]
    })
    .await;
    (a, map_a, b, map_b, release)
}

#[tokio::test(start_paused = true)]
async fn a_character_switched_off_while_it_is_looked_up_does_not_pass() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, b, map_b, release) = switched_off_during_its_lookup(&network, &dirs).await;
    map_b.set_presence(vec![online(BEE), online(CEE)]);
    let addr_b = address(&map_b).await;

    let lookups = a.esi.lookups();
    release.add_permits(10);
    eventually("CEE's lookup to be answered", || async {
        a.esi.lookups() == lookups + 1
    })
    .await;
    // A character checked after it is applied as usual.
    map_b.set_switch(DEE, true).await.unwrap();
    eventually("A to show DEE", || async {
        checks_of(&map_a, &addr_b).contains_key(&DEE)
    })
    .await;
    assert_eq!(
        verdicts_of(&map_a, &addr_b),
        [(BEE, Verdict::Passes), (DEE, Verdict::NotAllowed)]
    );
    wait_until_shown(&map_a, &[BEE]).await;
    a.installation.shutdown().await.unwrap();
    b.installation.shutdown().await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn a_character_switched_off_while_esi_fails_to_look_it_up_is_not_checked_again() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, b, map_b, release) = switched_off_during_its_lookup(&network, &dirs).await;
    let addr_b = address(&map_b).await;

    a.esi.set_esi_down(true);
    release.add_permits(10);
    eventually("CEE's lookup to fail", || async {
        a.esi.failed_lookups() == 1
    })
    .await;
    a.esi.set_esi_down(false);

    // Past ESI's retry (5 min).
    let lookups = a.esi.lookups();
    tokio::time::sleep(Duration::from_secs(6 * 60)).await;
    assert_eq!(a.esi.lookups(), lookups, "CEE isn't looked up again");
    assert_eq!(verdicts_of(&map_a, &addr_b), [(BEE, Verdict::Passes)]);
    a.installation.shutdown().await.unwrap();
    b.installation.shutdown().await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn a_character_switched_off_and_on_again_while_it_is_looked_up_passes() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, b, map_b, release) = switched_off_during_its_lookup(&network, &dirs).await;
    map_b.set_presence(vec![online(BEE), online(CEE)]);
    let addr_b = address(&map_b).await;

    map_b.set_switch(CEE, true).await.unwrap();
    eventually("A to look CEE up for its new token", || async {
        a.esi.stalled_lookups() == 2
    })
    .await;
    release.add_permits(10);
    // Now, not only when B renews CEE's token minutes later.
    tokio::time::timeout(
        Duration::from_secs(60),
        wait_until_shown(&map_a, &[BEE, CEE]),
    )
    .await
    .expect("the new token is applied");
    assert_eq!(
        verdicts_of(&map_a, &addr_b),
        [(BEE, Verdict::Passes), (CEE, Verdict::Passes)]
    );
    a.installation.shutdown().await.unwrap();
    b.installation.shutdown().await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn as_many_characters_as_allowed_switched_off_and_on_again_while_looked_up_all_pass() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, b, map_b) = connected(&network, &dirs, &[BEE, DEE]).await;
    let addr_b = address(&map_b).await;
    // With BEE and DEE, as many as can be on at once.
    let alts: Vec<u64> = (1..=MAX_GATE_CHARACTERS as u64 - 2)
        .map(|i| 91_000_000 + i)
        .collect();
    let switch = async |on: bool| {
        for &id in &alts {
            map_b.set_switch(id, on).await.unwrap();
        }
    };
    for &id in &alts {
        a.esi.set_affiliation(id, CORP, None);
        b.esi.set_affiliation(id, CORP, None);
    }

    let release = a.esi.stall_lookups();
    switch(true).await;
    eventually("A to look them up", || async {
        a.esi.stalled_lookups() == alts.len()
    })
    .await;
    switch(false).await;
    // Once A has taken DEE's `GateForget`, B has sent theirs too.
    map_b.set_switch(DEE, false).await.unwrap();
    eventually("A to stop showing DEE", || async {
        !checks_of(&map_a, &addr_b).contains_key(&DEE)
    })
    .await;
    switch(true).await;
    eventually("A to look them up for their new tokens", || async {
        a.esi.stalled_lookups() == 2 * alts.len()
    })
    .await;
    release.add_permits(1000);

    let all: Vec<(u64, Verdict)> = std::iter::once(BEE)
        .chain(alts.iter().copied())
        .map(|id| (id, Verdict::Passes))
        .collect();
    eventually("all of them to pass", || async {
        verdicts_of(&map_a, &addr_b) == all
    })
    .await;
    a.installation.shutdown().await.unwrap();
    b.installation.shutdown().await.unwrap();
}

// Dropped peers (ADR 0014).

const HOUR: Duration = Duration::from_secs(60 * 60);
const DAY: Duration = Duration::from_secs(24 * 60 * 60);

/// A and B sync, with BEE switched on for B; then BEE leaves for a
/// corporation outside the policy (as A's ESI sees it), and A drops B at
/// its next re-check. Returns once both sides know, with tokio's clock
/// within a second of the drop.
async fn dropped_pair(network: &MemoryNetwork, dirs: &Dirs) -> (Node, Member, Node, Member) {
    let (a, map_a, b) = gated_map(network, dirs).await;
    let map_b = join(&b, &map_a, &[BEE]).await;
    converge(&[&map_a, &map_b]).await;
    let (addr_a, addr_b) = (address(&map_a).await, address(&map_b).await);
    wait_for_peer(&map_a, &addr_b, Kind::Connected).await;

    a.esi.set_affiliation(BEE, OTHER_CORP, None);
    let deadline = tokio::time::Instant::now() + ONE_RECHECK;
    while refused(&map_a, &addr_b).is_none() {
        assert!(tokio::time::Instant::now() < deadline, "B wasn't dropped");
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
    let not_allowed = GateReason::NotAllowed;
    assert_eq!(
        refused(&map_a, &addr_b),
        Some(RefusalReason::TheirCharactersRefused(not_allowed))
    );
    wait_for_refusal(
        &map_b,
        &addr_a,
        RefusalReason::OurCharactersRefused(not_allowed),
    )
    .await;
    (a, map_a, b, map_b)
}

#[tokio::test(start_paused = true)]
async fn a_dropped_peer_is_redialed_only_once_its_checks_go_stale_and_refused_from_the_cache_before_then()
 {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, b, map_b) = dropped_pair(&network, &dirs).await;
    let dropped_at = tokio::time::Instant::now();
    let addr_a = address(&map_a).await;
    let addr_b = address(&map_b).await;
    let lookups = a.esi.lookups();

    // B dials in early (switching a character on dials at once): A refuses
    // it from its cache, without asking ESI.
    let dials_b = b.transport.dials();
    map_b.set_switch(BEE, false).await.unwrap();
    map_b.set_switch(BEE, true).await.unwrap();
    common::eventually("B to dial A", || async { b.transport.dials() > dials_b }).await;
    tokio::time::sleep(Duration::from_secs(5)).await;
    let not_allowed = GateReason::NotAllowed;
    wait_for_refusal(
        &map_b,
        &addr_a,
        RefusalReason::OurCharactersRefused(not_allowed),
    )
    .await;
    assert_eq!(a.esi.lookups(), lookups, "refused from the cache");
    assert!(map_a.known_peers().contains(&addr_b), "B stays known");
    assert!(map_b.known_peers().contains(&addr_a));

    // Neither side dials the other again within the hour.
    let (dials_a, dials_b) = (a.transport.dials(), b.transport.dials());
    tokio::time::sleep_until(dropped_at + HOUR - Duration::from_secs(60)).await;
    assert_eq!(
        a.transport.dials(),
        dials_a,
        "A waits for its checks to go stale"
    );
    assert_eq!(b.transport.dials(), dials_b, "B waits an hour");

    // Then A dials B and looks BEE up again. (B, refused once more, waits
    // another hour.)
    tokio::time::sleep_until(dropped_at + HOUR + Duration::from_secs(60)).await;
    common::eventually("A to redial", || async { a.transport.dials() > dials_a }).await;
    common::eventually("A to look BEE up again", || async {
        a.esi.lookups() > lookups
    })
    .await;
    assert!(refused(&map_a, &addr_b).is_some());
    a.installation.shutdown().await.unwrap();
    b.installation.shutdown().await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn a_dropped_member_is_left_out_of_invites_and_gets_back_in_once_its_character_rejoins() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, b, map_b) = dropped_pair(&network, &dirs).await;
    let (addr_a, addr_b) = (address(&map_a).await, address(&map_b).await);
    let invite = map_a.invite().await.unwrap();
    assert!(!invite.addresses().contains(&addr_b), "left out of invites");
    assert_eq!(map_a.dropped_peers()[&addr_b].characters, [BEE]);
    assert!(map_b.dropped_by().contains_key(&addr_a));

    // BEE rejoins an allowed alliance. Within the hour, the two meet
    // again, and BEE passes a fresh lookup.
    a.esi.set_affiliation(BEE, 98_000_009, Some(ALLIANCE));
    tokio::time::sleep(HOUR + Duration::from_secs(60)).await;
    wait_for_peer(&map_a, &addr_b, Kind::Connected).await;
    wait_for_peer(&map_b, &addr_a, Kind::Connected).await;
    add_system(&map_a, 31000002).await;
    converge(&[&map_a, &map_b]).await;
    assert!(map_a.dropped_peers().is_empty());
    assert!(map_b.dropped_by().is_empty());
    let invite = map_a.invite().await.unwrap();
    assert!(invite.addresses().contains(&addr_b), "back in invites");
    a.installation.shutdown().await.unwrap();
    b.installation.shutdown().await.unwrap();
}

/// Moves A's and B's wall clocks on by `by` (together, so their tokens
/// stay good to each other), then lets tokio's clock (which the wall clocks
/// follow) run past A's next redial of B, and returns once A has been in
/// touch with B again.
async fn one_redial(a: &Node, b: &Node, by: Duration) {
    let dials = a.transport.dials();
    a.esi.move_clock_ahead(by);
    b.esi.move_clock_ahead(by);
    tokio::time::sleep(HOUR + Duration::from_secs(60)).await;
    common::eventually("A to redial B", || async { a.transport.dials() > dials }).await;
    tokio::time::sleep(Duration::from_secs(1)).await;
}

fn not_allowed_for(member: &Member, peer: &polarized_runtime::OnionAddr) -> Duration {
    member.dropped_peers()[peer].not_allowed_for
}

#[tokio::test(start_paused = true)]
async fn a_peer_not_allowed_for_7_days_is_forgotten_not_counting_an_unreachable_stretch() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, b, map_b) = dropped_pair(&network, &dirs).await;
    let (addr_a, addr_b) = (address(&map_a).await, address(&map_b).await);
    let map_id = map_a.map_id();

    // Three days of `NotAllowed`, refused about once a day (each step is a
    // day and an hour).
    for _ in 0..3 {
        one_redial(&a, &b, DAY).await;
    }
    let three_days = not_allowed_for(&map_a, &addr_b);
    assert!(
        three_days >= 3 * DAY && three_days < 3 * DAY + 4 * HOUR,
        "{three_days:?}"
    );

    // Then five days in which the two can't reach each other: they don't
    // count.
    a.transport.set_blocked(true);
    b.transport.set_blocked(true);
    one_redial(&a, &b, 5 * DAY).await;
    assert_eq!(not_allowed_for(&map_a, &addr_b), three_days);

    // The clock survives a restart.
    let esi = a.esi.clone();
    a.installation.shutdown().await.unwrap();
    let a = Node::open_with(&network, &dirs, "a", esi).await;
    let map_a = a.installation.member(map_id).unwrap();
    assert_eq!(not_allowed_for(&map_a, &addr_b), three_days);
    b.transport.set_blocked(false);
    one_redial(&a, &b, HOUR).await;
    let counted = not_allowed_for(&map_a, &addr_b);
    assert!(
        counted < 4 * DAY,
        "the unreachable stretch counted: {counted:?}"
    );
    assert!(map_a.known_peers().contains(&addr_b));

    // Three more days: still known. A fourth: forgotten.
    for _ in 0..3 {
        one_redial(&a, &b, DAY).await;
    }
    assert!(map_a.known_peers().contains(&addr_b));
    let mut status_a = map_a.status();
    one_redial(&a, &b, DAY + HOUR).await;
    let forgotten = common::next_matching(&mut status_a, "B to be forgotten", |s| {
        matches!(s, Status::PeerForgotten { .. })
    })
    .await;
    assert_eq!(
        forgotten,
        Status::PeerForgotten {
            peer: addr_b.clone()
        }
    );
    assert!(!map_a.known_peers().contains(&addr_b));
    assert!(map_a.dropped_peers().is_empty());

    // The dropped side never forgets, and keeps dialing about hourly.
    assert!(map_b.known_peers().contains(&addr_a));
    assert!(map_b.dropped_by().contains_key(&addr_a));

    // Refusing the forgotten peer when it dials in writes nothing to A's
    // `map.json`: it is no longer a known peer.
    let before = map_json(&dirs, "a");
    let dials = b.transport.dials();
    tokio::time::sleep(HOUR + Duration::from_secs(60)).await;
    common::eventually("B to redial A", || async { b.transport.dials() > dials }).await;
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert_eq!(map_json(&dirs, "a"), before);

    // Once BEE rejoins, B's next dial gets a fresh lookup, and B is a known
    // peer again.
    a.esi.set_affiliation(BEE, 98_000_009, Some(ALLIANCE));
    tokio::time::sleep(HOUR + Duration::from_secs(60)).await;
    wait_for_peer(&map_a, &addr_b, Kind::Connected).await;
    assert!(map_a.known_peers().contains(&addr_b));
    add_system(&map_a, 31000002).await;
    converge(&[&map_a, &map_b]).await;
    a.installation.shutdown().await.unwrap();
    b.installation.shutdown().await.unwrap();
}

// What a member shows of its peers' gate characters (#196, ADR 0014).

/// `member`'s last check of each of `peer`'s gate characters.
fn checks_of(
    member: &Member,
    peer: &polarized_runtime::OnionAddr,
) -> BTreeMap<u64, polarized_runtime::Checked> {
    member
        .peer_gate_characters()
        .get(peer)
        .cloned()
        .unwrap_or_default()
}

#[tokio::test]
async fn a_peers_gate_characters_are_shown_with_their_checks_passing_or_not() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, b) = gated_map(&network, &dirs).await;
    b.esi.believe_outsiders();
    let map_b = join(&b, &map_a, &[OUTSIDER, BEE]).await;
    converge(&[&map_a, &map_b]).await;
    let addr_b = address(&map_b).await;

    let checks = checks_of(&map_a, &addr_b);
    assert_eq!(checks.keys().copied().collect::<Vec<_>>(), [BEE, OUTSIDER]);
    let bee = checks[&BEE];
    assert_eq!(bee.verdict, polarized_runtime::Verdict::Passes);
    assert!(!bee.in_grace);
    let affiliation = bee.affiliation.expect("looked up");
    assert_eq!(affiliation.alliance_id, Some(ALLIANCE));
    assert!(affiliation.checked_at <= a.esi.wall_clock());
    assert_eq!(
        checks[&OUTSIDER].verdict,
        polarized_runtime::Verdict::NotAllowed
    );
    a.installation.shutdown().await.unwrap();
    b.installation.shutdown().await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn a_recheck_with_esi_down_shows_a_peers_character_passing_on_grace() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, b) = gated_map(&network, &dirs).await;
    let map_b = join(&b, &map_a, &[BEE]).await;
    converge(&[&map_a, &map_b]).await;
    let addr_b = address(&map_b).await;
    let first = checks_of(&map_a, &addr_b)[&BEE].affiliation.unwrap();

    a.esi.set_esi_down(true);
    wait_one_recheck(&[&a, &b]).await;
    common::eventually("A to show BEE on grace", || async {
        checks_of(&map_a, &addr_b)[&BEE].in_grace
    })
    .await;
    let bee = checks_of(&map_a, &addr_b)[&BEE];
    assert_eq!(bee.verdict, polarized_runtime::Verdict::Passes);
    assert_eq!(bee.affiliation.unwrap().checked_at, first.checked_at);
    a.installation.shutdown().await.unwrap();
    b.installation.shutdown().await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn a_dropped_peer_keeps_its_characters_shown_as_not_allowed_across_a_restart() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, b, map_b) = dropped_pair(&network, &dirs).await;
    let addr_b = address(&map_b).await;
    let map_id = map_a.map_id();
    let not_allowed = polarized_runtime::Verdict::NotAllowed;
    common::eventually("A to show BEE as not allowed", || async {
        checks_of(&map_a, &addr_b).get(&BEE).map(|c| c.verdict) == Some(not_allowed)
    })
    .await;

    let esi = a.esi.clone();
    a.installation.shutdown().await.unwrap();
    let a = Node::open_with(&network, &dirs, "a", esi).await;
    let map_a = a.installation.member(map_id).unwrap();
    // Before either side dials the other again (an hour on).
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert_eq!(
        checks_of(&map_a, &addr_b).get(&BEE).map(|c| c.verdict),
        Some(not_allowed),
        "shown again after the restart"
    );
    a.installation.shutdown().await.unwrap();
    b.installation.shutdown().await.unwrap();
}

/// The characters `member` shows for `peer`, with each one's verdict.
fn verdicts_of(
    member: &Member,
    peer: &polarized_runtime::OnionAddr,
) -> Vec<(u64, polarized_runtime::Verdict)> {
    checks_of(member, peer)
        .into_iter()
        .map(|(id, c)| (id, c.verdict))
        .collect()
}

#[tokio::test(start_paused = true)]
async fn characters_switched_on_and_off_mid_session_come_and_go_from_the_peers_characters() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, b, map_b) = connected(&network, &dirs, &[BEE]).await;
    let addr_b = address(&map_b).await;
    let passes = polarized_runtime::Verdict::Passes;

    map_b.set_switch(CEE, true).await.unwrap();
    common::eventually("A to show CEE", || async {
        verdicts_of(&map_a, &addr_b) == [(BEE, passes), (CEE, passes)]
    })
    .await;

    map_b.set_switch(CEE, false).await.unwrap();
    common::eventually("A to stop showing CEE", || async {
        verdicts_of(&map_a, &addr_b) == [(BEE, passes)]
    })
    .await;

    // One that fails is shown as such.
    map_b.set_switch(OUTSIDER, true).await.unwrap();
    let not_allowed = polarized_runtime::Verdict::NotAllowed;
    common::eventually("A to show OUTSIDER as not allowed", || async {
        verdicts_of(&map_a, &addr_b) == [(BEE, passes), (OUTSIDER, not_allowed)]
    })
    .await;
    a.installation.shutdown().await.unwrap();
    b.installation.shutdown().await.unwrap();
}

// --- Owner key and signed snapshots (ADR 0018, #403) ---

/// The version of the ACL in force in `member`'s map, if any.
fn acl_version(member: &Member) -> Option<u64> {
    Some(member.roles()?.acl()?.version())
}

#[tokio::test]
async fn a_gated_map_gets_its_creators_key_as_owner_and_a_joiner_its_own_key() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, b) = gated_map(&network, &dirs).await;
    let owner = map_a
        .own_signing_key()
        .expect("a gated map has a signing key");
    assert_eq!(map_a.owner_key(), Some(owner));
    assert_eq!(map_a.roles().unwrap().owner(), Some(owner));
    let invite = map_a.invite().await.unwrap();
    assert_eq!(invite.owner_key(), Some(owner));

    let map_b = join(&b, &map_a, &[BEE]).await;
    assert_eq!(map_b.owner_key(), Some(owner));
    let joiner = map_b.own_signing_key().unwrap();
    assert_ne!(joiner, owner);
    converge(&[&map_a, &map_b]).await;
    // Each learns which address the other's key is at.
    let (addr_a, addr_b) = (address(&map_a).await, address(&map_b).await);
    eventually("the members' bindings to arrive", || async {
        let (held_a, held_b) = (
            map_a.role_snapshots().unwrap(),
            map_b.role_snapshots().unwrap(),
        );
        held_a.address_of(joiner) == Some(addr_b.public_key())
            && held_b.address_of(owner) == Some(addr_a.public_key())
    })
    .await;
    // The secret key is in the local record only, never in the map.
    assert!(map_json(&dirs, "b").contains("\"signing_key\""));

    let ungated = a.installation.create_map(name("Open")).await.unwrap();
    assert_eq!(ungated.owner_key(), None);
    assert_eq!(ungated.own_signing_key(), None);
    assert!(ungated.roles().is_none());
    a.installation.shutdown().await.unwrap();
    b.installation.shutdown().await.unwrap();
}

#[tokio::test]
async fn two_members_converge_on_the_newest_acl_in_the_handshake() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, b) = gated_map(&network, &dirs).await;
    // Signed before B ever connects: B gets it in its first handshake.
    map_a.sign_acl(true, vec![ARR, BEE]).await.unwrap();
    let map_b = join(&b, &map_a, &[BEE]).await;
    eventually("B to get the owner's ACL", || async {
        acl_version(&map_b) == Some(1)
    })
    .await;

    // A makes B a manager, then goes offline; B signs a newer ACL alone.
    let manager = map_b.own_signing_key().unwrap();
    map_a.sign_managers(vec![manager]).await.unwrap();
    eventually("B to become a manager", || async {
        map_b.roles().unwrap().managers() == [manager]
    })
    .await;
    let map_id = map_a.map_id();
    let esi_a = a.esi.clone();
    a.installation.shutdown().await.unwrap();
    map_b.sign_acl(true, vec![ARR, BEE, CEE]).await.unwrap();
    assert_eq!(acl_version(&map_b), Some(2));

    // Back online, A takes B's ACL: it kept the managers list on disk, so
    // B's signature counts.
    let a = Node::open_with(&network, &dirs, "a", esi_a).await;
    let map_a = a.installation.member(map_id).unwrap();
    assert_eq!(map_a.roles().unwrap().managers(), [manager]);
    eventually("A to get B's newer ACL", || async {
        acl_version(&map_a) == Some(2)
    })
    .await;
    assert_eq!(
        map_a.roles().unwrap().acl().unwrap().character_ids(),
        [ARR, BEE, CEE]
    );
    a.installation.shutdown().await.unwrap();
    b.installation.shutdown().await.unwrap();
}

#[tokio::test]
async fn a_snapshot_signed_during_a_session_reaches_a_third_peer_through_a_second() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, b) = gated_map(&network, &dirs).await;
    let map_b = join(&b, &map_a, &[BEE]).await;
    converge(&[&map_a, &map_b]).await;

    // C's invite lists only B, and it joins while A is offline. The two can't
    // reach each other later either.
    let (map_id, addr_a) = (map_a.map_id(), address(&map_a).await);
    a.installation.shutdown().await.unwrap();
    let c = Node::open(&network, &dirs, "c").await;
    let from_b = map_b.invite().await.unwrap();
    let addr_b = address(&map_b).await;
    let invite = polarized_runtime::Invite::new(
        from_b.map_id(),
        from_b.secret().clone(),
        from_b.name().clone(),
        vec![addr_b.clone()],
    )
    .unwrap()
    .with_policy(from_b.policy().unwrap().clone())
    .with_owner_key(from_b.owner_key().unwrap());
    let map_c = c
        .installation
        .join_switched_on(invite, &[CEE])
        .await
        .unwrap()
        .member;
    wait_for_peer(&map_c, &addr_b, Kind::Connected).await;
    assert_eq!(acl_version(&map_c), None);
    // `address` needs the map.
    converge(&[&map_b, &map_c]).await;
    let addr_c = address(&map_c).await;
    network.keep_apart(&addr_a, &addr_c);
    let a = Node::open_with(&network, &dirs, "a", a.esi.clone()).await;
    let map_a = a.installation.member(map_id).unwrap();
    wait_for_peer(&map_a, &addr_b, Kind::Connected).await;

    map_a.sign_acl(true, vec![ARR, BEE, CEE]).await.unwrap();
    eventually("C to get A's ACL through B", || async {
        acl_version(&map_c) == Some(1)
    })
    .await;
    assert!(!map_a.peers().contains_key(&addr_c), "A never met C");
    a.installation.shutdown().await.unwrap();
    b.installation.shutdown().await.unwrap();
    c.installation.shutdown().await.unwrap();
}

#[tokio::test]
async fn an_older_snapshot_never_replaces_a_newer_one() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, _b) = gated_map(&network, &dirs).await;
    map_a.sign_acl(true, vec![ARR, BEE]).await.unwrap();
    let old = map_a.role_snapshots().unwrap();
    map_a.sign_acl(true, vec![ARR]).await.unwrap();
    let before = map_json(&dirs, "a");

    assert!(!map_a.insert_snapshots(&old).await.unwrap());
    assert_eq!(acl_version(&map_a), Some(2));
    assert_eq!(map_json(&dirs, "a"), before);
    a.installation.shutdown().await.unwrap();
}

#[tokio::test]
async fn only_the_owner_or_a_manager_can_sign() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, b) = gated_map(&network, &dirs).await;
    let map_b = join(&b, &map_a, &[BEE]).await;
    converge(&[&map_a, &map_b]).await;
    assert!(matches!(
        map_b.sign_acl(true, vec![BEE]).await,
        Err(SignError::NotPermitted)
    ));
    assert!(matches!(
        map_b.sign_managers(vec![]).await,
        Err(SignError::NotPermitted)
    ));
    assert_eq!(acl_version(&map_b), None);

    let ungated = a.installation.create_map(name("Open")).await.unwrap();
    assert!(matches!(
        ungated.sign_acl(true, vec![ARR]).await,
        Err(SignError::NoOwnerKey)
    ));
    a.installation.shutdown().await.unwrap();
    b.installation.shutdown().await.unwrap();
}

#[tokio::test]
async fn the_owner_hands_ownership_over_to_a_manager() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, b) = gated_map(&network, &dirs).await;
    let map_b = join(&b, &map_a, &[BEE]).await;
    converge(&[&map_a, &map_b]).await;
    let to = map_b.own_signing_key().unwrap();
    assert!(
        matches!(map_a.hand_over(to).await, Err(SignError::Invalid(_))),
        "only to a manager"
    );
    map_a.sign_managers(vec![to]).await.unwrap();
    map_a.hand_over(to).await.unwrap();
    eventually("B to own the map", || async {
        map_b.roles().unwrap().owner() == Some(to)
    })
    .await;
    a.installation.shutdown().await.unwrap();
    b.installation.shutdown().await.unwrap();
}

#[tokio::test]
async fn the_acl_in_force_survives_a_handover_on_every_peer() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, b) = gated_map(&network, &dirs).await;
    let map_b = join(&b, &map_a, &[BEE]).await;
    let c = Node::open(&network, &dirs, "c").await;
    let map_c = join(&c, &map_a, &[CEE]).await;
    converge(&[&map_a, &map_b, &map_c]).await;
    map_a.sign_acl(true, vec![ARR, BEE, CEE]).await.unwrap();
    let heir = map_b.own_signing_key().unwrap();
    map_a.sign_managers(vec![heir]).await.unwrap();

    map_a.hand_over(heir).await.unwrap();

    // The old owner is no longer owner or manager, yet the ACL it signed
    // stays in force everywhere instead of falling back to none.
    eventually("every peer to see B own the map with A's ACL", || async {
        [&map_a, &map_b, &map_c].iter().all(|m| {
            let roles = m.roles().unwrap();
            roles.owner() == Some(heir)
                && roles
                    .acl()
                    .is_some_and(|acl| acl.enabled() && acl.version() == 1)
        })
    })
    .await;
    for node in [&a, &b, &c] {
        node.installation.shutdown().await.unwrap();
    }
    // And after a restart, read back from each map record.
    let c = Node::open(&network, &dirs, "c").await;
    let map_c = c.installation.member(map_a.map_id()).unwrap();
    assert_eq!(acl_version(&map_c), Some(1));
    c.installation.shutdown().await.unwrap();
}

/// A opens a gated map written before ACLs: a policy and no owner key,
/// with ARR switched on.
async fn old_gated_map(network: &MemoryNetwork, dirs: &Dirs) -> (Node, Member) {
    use polarized_core::{ActorId, MapDocument, MapId};
    use polarized_store::{DataDir, MapRecord, MapSecret};

    let map_id = MapId([42; 16]);
    {
        let dir = DataDir::open(dirs.path("a")).unwrap();
        let actor = ActorId(vec![1; 16]);
        let mut doc = MapDocument::create(map_id, name("Old"), actor.clone());
        let record = MapRecord {
            map_id,
            epoch: Some(doc.id().epoch),
            onion_nickname: "pz-old-gated".to_owned(),
            actor_id: actor,
            secret: MapSecret([5; 32]),
            switches: [(ARR, true)].into(),
            switch_default: false,
            known_peers: Vec::new(),
            policy: Some(policy()),
            gate_drops: Default::default(),
            roles: None,
            presence_shown: Default::default(),
            heard_of: Default::default(),
            known_seen: Default::default(),
        };
        dir.create_map(&record, &doc.save()).unwrap();
    }
    let a = Node::open(network, dirs, "a").await;
    let map_a = a.installation.member(map_id).unwrap();
    (a, map_a)
}

#[tokio::test]
async fn a_gated_map_from_before_owner_keys_keeps_syncing_without_one() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a) = old_gated_map(&network, &dirs).await;
    assert_eq!(map_a.owner_key(), None);
    let invite = map_a.invite().await.unwrap();
    assert_eq!(invite.owner_key(), None, "a v2 invite");
    assert!(matches!(
        map_a.sign_acl(true, vec![ARR]).await,
        Err(SignError::NoOwnerKey)
    ));

    let b = Node::open(&network, &dirs, "b").await;
    let map_b = join(&b, &map_a, &[BEE]).await;
    add_system(&map_a, 31000001).await;
    converge(&[&map_a, &map_b]).await;
    assert_eq!(map_b.owner_key(), None);
    assert!(!map_json(&dirs, "b").contains("\"acl\""));
    a.installation.shutdown().await.unwrap();
    b.installation.shutdown().await.unwrap();
}

// --- Managers and ownership (#406) ---

#[tokio::test]
async fn a_removed_managers_acl_stops_counting_on_every_peer() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, b) = gated_map(&network, &dirs).await;
    let map_b = join(&b, &map_a, &[BEE]).await;
    let c = Node::open(&network, &dirs, "c").await;
    let map_c = join(&c, &map_a, &[CEE]).await;
    converge(&[&map_a, &map_b, &map_c]).await;
    map_a.sign_acl(true, vec![ARR, BEE, CEE]).await.unwrap();
    let manager = map_b.own_signing_key().unwrap();
    map_a.sign_managers(vec![manager]).await.unwrap();
    eventually("B to become a manager", || async {
        map_b.roles().unwrap().managers() == [manager]
    })
    .await;
    // Still admitting everyone, so nobody is dropped (#404).
    map_b.sign_acl(true, vec![ARR, BEE, CEE]).await.unwrap();
    eventually("every peer to take B's ACL", || async {
        [&map_a, &map_b, &map_c]
            .iter()
            .all(|m| acl_version(m) == Some(2))
    })
    .await;

    map_a.sign_managers(vec![]).await.unwrap();

    eventually("every peer to go back to the owner's ACL", || async {
        [&map_a, &map_b, &map_c]
            .iter()
            .all(|m| acl_version(m) == Some(1))
    })
    .await;
    assert!(matches!(
        map_b.sign_acl(true, vec![BEE]).await,
        Err(SignError::NotPermitted)
    ));
    for node in [a, b, c] {
        node.installation.shutdown().await.unwrap();
    }
}

#[tokio::test]
async fn a_forked_chain_freezes_owner_actions_and_leaves_the_acl_editable() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, b) = gated_map(&network, &dirs).await;
    let map_b = join(&b, &map_a, &[BEE]).await;
    converge(&[&map_a, &map_b]).await;
    let manager = map_b.own_signing_key().unwrap();
    map_a.sign_managers(vec![manager]).await.unwrap();

    map_a.fork_ownership(manager).await.unwrap();

    eventually("B to see the fork", || async {
        matches!(
            map_b.roles().unwrap().ownership(),
            polarized_core::Ownership::Forked(_)
        )
    })
    .await;
    for member in [&map_a, &map_b] {
        assert!(matches!(
            member.sign_managers(vec![]).await,
            Err(SignError::NotPermitted)
        ));
    }
    map_b.sign_acl(true, vec![ARR, BEE]).await.unwrap();
    eventually("A to take the manager's ACL", || async {
        acl_version(&map_a) == Some(1)
    })
    .await;
    // The key the chain forked at can still edit the ACL too.
    map_a.sign_acl(true, vec![ARR, BEE, CEE]).await.unwrap();
    eventually("B to take the forked owner's ACL", || async {
        acl_version(&map_b) == Some(2)
    })
    .await;
    a.installation.shutdown().await.unwrap();
    b.installation.shutdown().await.unwrap();
}

// --- The gate checks the ACL (ADR 0018, #404) ---

#[tokio::test]
async fn with_the_acl_on_a_listed_character_passes_and_an_unlisted_one_is_refused_as_not_admitted()
{
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, b) = gated_map(&network, &dirs).await;
    map_a.sign_acl(true, vec![ARR, BEE]).await.unwrap();

    // CEE is in the allowed corporation, but not on the ACL.
    let map_b = join(&b, &map_a, &[CEE]).await;
    map_b.play_dishonest();
    let (addr_a, addr_b) = (address(&map_a).await, only_peer(&map_a).await);
    let not_admitted = GateReason::NotAdmitted;
    wait_for_refusal(
        &map_b,
        &addr_a,
        RefusalReason::OurCharactersRefused(not_admitted),
    )
    .await;
    wait_for_refusal(
        &map_a,
        &addr_b,
        RefusalReason::TheirCharactersRefused(not_admitted),
    )
    .await;
    assert!(!map_a.known_peers().contains(&addr_b));
    assert_eq!(
        verdicts_of(&map_a, &addr_b),
        [(CEE, Verdict::NotAdmitted)],
        "shown as not admitted"
    );

    // BEE, on the ACL and in the allowed alliance, passes.
    let c = Node::open(&network, &dirs, "c").await;
    let map_c = join(&c, &map_a, &[BEE]).await;
    converge(&[&map_a, &map_c]).await;
    a.installation.shutdown().await.unwrap();
    b.installation.shutdown().await.unwrap();
    c.installation.shutdown().await.unwrap();
}

#[tokio::test]
async fn a_listed_character_outside_the_policy_is_still_refused_as_not_allowed() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, b) = gated_map(&network, &dirs).await;
    map_a.sign_acl(true, vec![ARR, OUTSIDER]).await.unwrap();
    b.esi.believe_outsiders();
    let map_b = join(&b, &map_a, &[OUTSIDER]).await;
    let addr_b = only_peer(&map_a).await;
    let not_allowed = RefusalReason::TheirCharactersRefused(GateReason::NotAllowed);
    wait_for_refusal(&map_a, &addr_b, not_allowed).await;
    drop(map_b);
    a.installation.shutdown().await.unwrap();
    b.installation.shutdown().await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn taking_characters_off_the_acl_mid_session_drops_them_then_the_peer_which_is_forgotten() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, b) = gated_map(&network, &dirs).await;
    map_a.sign_acl(true, vec![ARR, BEE, CEE]).await.unwrap();
    let map_b = join(&b, &map_a, &[BEE, CEE]).await;
    converge(&[&map_a, &map_b]).await;
    let (addr_a, addr_b) = (address(&map_a).await, address(&map_b).await);
    map_b.set_presence(vec![online(BEE), online(CEE)]);
    wait_until_shown(&map_a, &[BEE, CEE]).await;
    let mut status_a = map_a.status();
    let mut status_b = map_b.status();
    // No ESI is needed to drop a character off the ACL.
    a.esi.set_esi_down(true);

    // CEE goes: A stops showing it at once; BEE keeps the session.
    map_a.sign_acl(true, vec![ARR, BEE]).await.unwrap();
    wait_until_shown(&map_a, &[BEE]).await;
    assert!(common::peer_is(&map_a, &addr_b, Kind::Connected));
    // B switches its own CEE off.
    assert_eq!(
        next_switched_off(&mut status_b).await,
        (CEE, OffReason::NotAdmitted, false)
    );
    assert_eq!(map_b.switched_on(), [BEE]);

    // BEE goes too: A drops B with `GateDrop(NotAdmitted)`.
    map_a.sign_acl(true, vec![ARR]).await.unwrap();
    let not_admitted = GateReason::NotAdmitted;
    let dropped = common::next_matching(&mut status_a, "B to be dropped", |s| {
        matches!(s, Status::PeerDropped { .. })
    })
    .await;
    assert_eq!(
        dropped,
        Status::PeerDropped {
            peer: addr_b.clone(),
            reason: not_admitted
        }
    );
    wait_for_refusal(
        &map_b,
        &addr_a,
        RefusalReason::OurCharactersRefused(not_admitted),
    )
    .await;
    assert_eq!(shown(&map_a), Vec::<u64>::new());
    assert_eq!(a.esi.failed_lookups(), 0, "ESI was never asked");

    // Forgotten at once, and never dialed again.
    common::eventually("A to forget B", || async {
        !map_a.known_peers().contains(&addr_b)
    })
    .await;
    assert!(map_a.dropped_peers().is_empty());
    let dials = a.transport.dials();
    tokio::time::sleep(REDIAL_INTERVAL * 5).await;
    assert_eq!(a.transport.dials(), dials, "A never dialed B again");
    add_system(&map_b, 31000003).await;
    tokio::time::sleep(REDIAL_INTERVAL * 2).await;
    assert_eq!(systems(&map_a).await, [31000001]);
    a.installation.shutdown().await.unwrap();
    b.installation.shutdown().await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn a_character_put_straight_back_on_the_acl_passes_again_at_once() {
    // #463
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, b) = gated_map(&network, &dirs).await;
    map_a.sign_acl(true, vec![ARR, BEE, CEE]).await.unwrap();
    let map_b = join(&b, &map_a, &[BEE, CEE]).await;
    converge(&[&map_a, &map_b]).await;
    map_b.set_presence(vec![online(BEE), online(CEE)]);
    wait_until_shown(&map_a, &[BEE, CEE]).await;
    let addr_b = address(&map_b).await;
    let lookups = a.esi.lookups();

    // B doesn't get the ACL without CEE before CEE is back on it.
    b.transport.stall_reads();
    map_a.sign_acl(true, vec![ARR, BEE]).await.unwrap();
    eventually("A to take CEE out", || async {
        verdicts_of(&map_a, &addr_b) == [(BEE, Verdict::Passes), (CEE, Verdict::NotAdmitted)]
    })
    .await;
    map_a.sign_acl(true, vec![ARR, BEE, CEE]).await.unwrap();
    tokio::time::sleep(Duration::from_secs(60)).await;
    assert_eq!(map_b.switched_on(), [BEE, CEE], "B never switched CEE off");
    assert_eq!(
        verdicts_of(&map_a, &addr_b),
        [(BEE, Verdict::Passes), (CEE, Verdict::Passes)]
    );
    assert_eq!(shown(&map_a), [BEE, CEE]);
    assert_eq!(a.esi.lookups(), lookups, "its affiliation is still fresh");
    a.installation.shutdown().await.unwrap();
    b.installation.shutdown().await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn a_character_esi_left_out_past_the_grace_period_passes_within_a_retry_of_its_answer() {
    // #463
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, b, map_b) = connected(&network, &dirs, &[BEE, CEE]).await;
    let addr_b = address(&map_b).await;

    // CEE's last good check is almost 24 h old when B connects again.
    a.esi.world().left_out.insert(CEE);
    let ahead = DAY - Duration::from_secs(5 * 60);
    a.esi.move_clock_ahead(ahead);
    b.esi.move_clock_ahead(ahead);
    b.transport.cut();
    wait_for_peer(&map_a, &addr_b, Kind::Unreachable).await;
    wait_for_peer(&map_a, &addr_b, Kind::Connected).await;
    map_b.set_presence(vec![online(BEE), online(CEE)]);
    wait_until_shown(&map_a, &[BEE, CEE]).await;
    // B sends no new token for CEE from now on.
    b.esi.stop_tokens(CEE);

    // A re-check finds it too old.
    let ten_minutes = tokio::time::Instant::now() + Duration::from_secs(10 * 60);
    while verdicts_of(&map_a, &addr_b) != [(BEE, Verdict::Passes), (CEE, Verdict::Unverifiable)] {
        assert!(tokio::time::Instant::now() < ten_minutes, "CEE passes");
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
    eventually("A to hide CEE", || async { shown(&map_a) == [BEE] }).await;

    a.esi.world().left_out.remove(&CEE);
    let retry = Duration::from_secs(5 * 60);
    tokio::time::sleep(retry + Duration::from_secs(1)).await;
    assert_eq!(
        verdicts_of(&map_a, &addr_b),
        [(BEE, Verdict::Passes), (CEE, Verdict::Passes)]
    );
    assert_eq!(shown(&map_a), [BEE, CEE]);
    a.installation.shutdown().await.unwrap();
    b.installation.shutdown().await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn a_peer_off_the_acl_that_hangs_up_before_its_gate_drop_is_sent_is_still_forgotten() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, b) = gated_map(&network, &dirs).await;
    map_a.sign_acl(true, vec![ARR, BEE]).await.unwrap();
    let map_b = join(&b, &map_a, &[BEE]).await;
    converge(&[&map_a, &map_b]).await;
    let addr_b = address(&map_b).await;
    // Reconnected by A, so that A's transport controls the connection.
    b.transport.set_blocked(true);
    b.transport.cut();
    wait_for_peer(&map_a, &addr_b, Kind::Unreachable).await;
    wait_for_peer(&map_a, &addr_b, Kind::Connected).await;
    let mut status_a = map_a.status();

    // A drops B, but B hangs up before A's `GateDrop` is out, as it does
    // when another member's copy of the ACL reached it first.
    a.transport.stall_writes();
    map_a.sign_acl(true, vec![ARR]).await.unwrap();
    common::next_matching(&mut status_a, "B to be dropped", |s| {
        matches!(s, Status::PeerDropped { .. })
    })
    .await;
    a.transport.cut();

    common::eventually("A to forget B", || async {
        !map_a.known_peers().contains(&addr_b)
    })
    .await;
    let dials = a.transport.dials();
    tokio::time::sleep(REDIAL_INTERVAL * 5).await;
    assert_eq!(a.transport.dials(), dials, "A never dialed B again");
    a.installation.shutdown().await.unwrap();
    b.installation.shutdown().await.unwrap();
}

/// A and B share a gated map whose ACL lists ARR, BEE and CEE, B with BEE
/// switched on, on a connection A dialed: once A's transport stalls its
/// writes, a peer A drops isn't told, so its session lives on. A re-checks
/// on `timing`, its wall clock `ahead` of B's.
async fn b_dialed_by_a(
    network: &MemoryNetwork,
    dirs: &Dirs,
    timing: RecheckTiming,
    ahead: Duration,
) -> (Node, Member, Node, Member) {
    let esi_a = FakeEsi::new();
    esi_a.world().timing = timing;
    esi_a.move_clock_ahead(ahead);
    let (a, map_a, b) = gated_map_with(network, dirs, esi_a, FakeEsi::new()).await;
    map_a.sign_acl(true, vec![ARR, BEE, CEE]).await.unwrap();
    let map_b = join(&b, &map_a, &[BEE]).await;
    converge(&[&map_a, &map_b]).await;
    let addr_b = address(&map_b).await;
    b.transport.set_blocked(true);
    b.transport.cut();
    wait_for_peer(&map_a, &addr_b, Kind::Unreachable).await;
    wait_for_peer(&map_a, &addr_b, Kind::Connected).await;
    (a, map_a, b, map_b)
}

/// How far A's clock is ahead of B's in tests where B's token must lapse
/// for A before A's does for B, on a connection [`b_dialed_by_a`].
const A_AHEAD: Duration = Duration::from_secs(5 * 60);

/// Waits until a minute before B's token lapses for A, whose clock is
/// [`A_AHEAD`]. A only stalls its writes from then on: B closes a session on
/// which it has heard nothing for [`IDLE_TIMEOUT`].
async fn a_minute_before_bs_token_lapses() {
    let _: () = const { assert!(IDLE_TIMEOUT.as_secs() > 2 * 60) };
    tokio::time::sleep(TOKEN_LIFETIME - A_AHEAD).await;
}

/// Why peers were dropped, of the statuses waiting on `status`.
fn drops(status: &mut tokio::sync::broadcast::Receiver<Status>) -> Vec<GateReason> {
    std::iter::from_fn(|| status.try_recv().ok())
        .filter_map(|s| match s {
            Status::PeerDropped { reason, .. } => Some(reason),
            _ => None,
        })
        .collect()
}

#[tokio::test(start_paused = true)]
async fn a_recheck_leaves_a_peer_already_dropped_for_the_acl_alone() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let every = RecheckTiming::Every(SHORT_RECHECK);
    let (a, map_a, b, map_b) = b_dialed_by_a(&network, &dirs, every, Duration::ZERO).await;
    let addr_b = address(&map_b).await;
    let mut status_a = map_a.status();

    // A drops B, but the `GateDrop` doesn't get out before two re-checks.
    a.transport.stall_writes();
    map_a.sign_acl(true, vec![ARR]).await.unwrap();
    tokio::time::sleep(TWO_SHORT_RECHECKS).await;
    let not_admitted = GateReason::NotAdmitted;
    assert_eq!(drops(&mut status_a), [not_admitted]);
    assert_eq!(
        refused(&map_a, &addr_b),
        Some(RefusalReason::TheirCharactersRefused(not_admitted))
    );

    a.transport.cut();
    eventually("A to forget B", || async {
        !map_a.known_peers().contains(&addr_b)
    })
    .await;
    assert_eq!(drops(&mut status_a), []);
    a.installation.shutdown().await.unwrap();
    b.installation.shutdown().await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn a_recheck_says_nothing_of_a_peer_whose_last_token_lapsed_already() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let every = RecheckTiming::Every(SHORT_RECHECK);
    // A's clock is ahead, so B's token lapses for A before A's does for B.
    let (a, map_a, b, _map_b) = b_dialed_by_a(&network, &dirs, every, A_AHEAD).await;
    let mut status_a = map_a.status();

    b.esi.stop_tokens(BEE);
    a_minute_before_bs_token_lapses().await;
    a.transport.stall_writes();
    let lapsed = dropped_within(&mut status_a, TOKEN_LIFETIME).await;
    assert!(matches!(
        lapsed,
        Some(Status::PeerDropped {
            reason: GateReason::BadToken,
            ..
        })
    ));

    // The `GateDrop` doesn't get out before two re-checks.
    tokio::time::sleep(TWO_SHORT_RECHECKS).await;
    assert_eq!(drops(&mut status_a), []);
    a.installation.shutdown().await.unwrap();
    b.installation.shutdown().await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn a_peer_whose_last_token_lapsed_is_refused_at_once_and_nothing_more_is_taken_from_it() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    // A's clock is ahead, so B's token lapses for A before A's does for B.
    let hourly = RecheckTiming::default();
    let (a, map_a, b, map_b) = b_dialed_by_a(&network, &dirs, hourly, A_AHEAD).await;
    let addr_b = address(&map_b).await;
    let before = systems(&map_a).await;
    let mut status_a = map_a.status();

    // The `GateDrop` doesn't get out, so the session lives on.
    b.esi.stop_tokens(BEE);
    a_minute_before_bs_token_lapses().await;
    a.transport.stall_writes();
    let lapsed = dropped_within(&mut status_a, TOKEN_LIFETIME).await;
    assert!(lapsed.is_some());
    assert_eq!(
        refused(&map_a, &addr_b),
        Some(RefusalReason::TheirCharactersRefused(GateReason::BadToken))
    );
    add_system(&map_b, 31000005).await;
    tokio::time::sleep(Duration::from_secs(5)).await;
    assert_eq!(systems(&map_a).await, before);
    a.installation.shutdown().await.unwrap();
    b.installation.shutdown().await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn a_dropped_peer_that_has_vanished_does_not_hold_its_session_open() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let hourly = RecheckTiming::default();
    let (a, map_a, b, _map_b) = b_dialed_by_a(&network, &dirs, hourly, A_AHEAD).await;
    let mut status_a = map_a.status();

    // B vanishes without closing the connection, so A can't tell it that
    // its last token lapsed.
    b.esi.stop_tokens(BEE);
    a_minute_before_bs_token_lapses().await;
    let vanished = tokio::time::Instant::now();
    a.transport.stall_reads();
    a.transport.stall_writes();
    let lapsed = dropped_within(&mut status_a, Duration::from_secs(90)).await;
    assert!(lapsed.is_some());

    // Once the session has ended, B is redialed.
    let dials = a.transport.dials();
    tokio::time::sleep_until(vanished + IDLE_TIMEOUT + REDIAL_INTERVAL).await;
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert_eq!(a.transport.dials(), dials + 1);
    a.installation.shutdown().await.unwrap();
    b.installation.shutdown().await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn a_dropped_peer_that_switches_a_character_on_stays_dropped_for_the_first_reason() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let every = RecheckTiming::Every(SHORT_RECHECK);
    let (a, map_a, b, map_b) = b_dialed_by_a(&network, &dirs, every, Duration::ZERO).await;
    let addr_b = address(&map_b).await;
    let mut status_a = map_a.status();

    // B doesn't hear that A dropped it for BEE, and switches CEE on.
    a.transport.stall_writes();
    map_a.sign_acl(true, vec![ARR, CEE]).await.unwrap();
    let release = a.esi.stall_lookups();
    map_b.set_presence(vec![online(CEE)]);
    map_b.set_switch(CEE, true).await.unwrap();
    eventually("A to look CEE up", || async { a.esi.stalled_lookups() > 0 }).await;
    release.add_permits(100);
    tokio::time::sleep(Duration::from_secs(5)).await;
    assert_eq!(shown(&map_a), Vec::<u64>::new());
    // Nor does it matter that CEE would fail the next re-checks.
    a.esi.set_affiliation(CEE, OTHER_CORP, None);
    tokio::time::sleep(TWO_SHORT_RECHECKS).await;
    let not_admitted = GateReason::NotAdmitted;
    assert_eq!(drops(&mut status_a), [not_admitted]);
    assert_eq!(
        refused(&map_a, &addr_b),
        Some(RefusalReason::TheirCharactersRefused(not_admitted))
    );

    a.transport.cut();
    eventually("A to forget B", || async {
        !map_a.known_peers().contains(&addr_b)
    })
    .await;
    a.installation.shutdown().await.unwrap();
    b.installation.shutdown().await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn a_peer_dropped_for_the_acl_is_not_dropped_again_when_its_token_lapses() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    // A's clock is ahead, so B's token lapses for A before A's does for B.
    let hourly = RecheckTiming::default();
    let (a, map_a, b, _map_b) = b_dialed_by_a(&network, &dirs, hourly, A_AHEAD).await;
    let mut status_a = map_a.status();

    a_minute_before_bs_token_lapses().await;
    a.transport.stall_writes();
    map_a.sign_acl(true, vec![ARR]).await.unwrap();
    tokio::time::sleep(Duration::from_secs(90)).await;
    assert_eq!(drops(&mut status_a), [GateReason::NotAdmitted]);
    a.installation.shutdown().await.unwrap();
    b.installation.shutdown().await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn a_dropped_peer_that_switches_that_character_off_is_forgotten_at_once() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let hourly = RecheckTiming::default();
    let (a, map_a, b, map_b) = b_dialed_by_a(&network, &dirs, hourly, Duration::ZERO).await;
    let addr_b = address(&map_b).await;
    let mut status_a = map_a.status();

    // B doesn't hear that A dropped it, and stays connected with CEE.
    a.transport.stall_writes();
    map_a.sign_acl(true, vec![ARR]).await.unwrap();
    map_b.set_switch(CEE, true).await.unwrap();
    map_b.set_switch(BEE, false).await.unwrap();
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert!(!map_a.known_peers().contains(&addr_b));
    assert_eq!(drops(&mut status_a), [GateReason::NotAdmitted]);
    a.installation.shutdown().await.unwrap();
    b.installation.shutdown().await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn a_dropped_peer_let_back_in_on_a_new_connection_is_not_forgotten_when_that_one_ends() {
    let network = MemoryNetwork::new();
    // A connection B dials only replaces the one A dialed if B's address is
    // the smaller (ADR 0006).
    let (_dirs, a, map_a, b, addr_b) = loop {
        let dirs = Dirs::new();
        let hourly = RecheckTiming::default();
        let (a, map_a, b, map_b) = b_dialed_by_a(&network, &dirs, hourly, Duration::ZERO).await;
        let addr_b = address(&map_b).await;
        if addr_b < address(&map_a).await {
            break (dirs, a, map_a, b, addr_b);
        }
        a.installation.shutdown().await.unwrap();
        b.installation.shutdown().await.unwrap();
    };

    // A drops B on a connection that is dead, which A doesn't notice.
    a.transport.stall_writes();
    a.transport.stall_reads();
    a.transport.set_blocked(true);
    map_a.sign_acl(true, vec![ARR]).await.unwrap();
    let not_admitted = RefusalReason::TheirCharactersRefused(GateReason::NotAdmitted);
    wait_for_refusal(&map_a, &addr_b, not_admitted).await;

    // The ACL lets B in again, and B dials A.
    map_a.sign_acl(true, vec![ARR, BEE]).await.unwrap();
    b.transport.set_blocked(false);
    a.transport.cut();
    wait_for_peer(&map_a, &addr_b, Kind::Connected).await;

    // The new connection ends for no reason of the gate's.
    b.transport.set_blocked(true);
    b.transport.cut();
    wait_for_peer(&map_a, &addr_b, Kind::Unreachable).await;
    assert!(map_a.known_peers().contains(&addr_b));
    a.installation.shutdown().await.unwrap();
    b.installation.shutdown().await.unwrap();
}

/// B joins A's map, whose ACL lists BEE and CEE, with `characters` switched
/// on; A signs an ACL of `then` once its handshake has found them on the
/// old one, while it waits for their lookup (#433). In real time: a paused
/// clock would jump ahead and time the handshake out. B leaves its
/// characters on whatever the ACL says, so what A makes of them shows.
async fn acl_changed_while_connecting(
    network: &MemoryNetwork,
    dirs: &Dirs,
    characters: &[u64],
    then: Vec<u64>,
) -> (Node, Member, Node, Member) {
    let (a, map_a, b) = gated_map(network, dirs).await;
    map_a.sign_acl(true, vec![ARR, BEE, CEE]).await.unwrap();
    let release = a.esi.stall_lookups();
    let map_b = join(&b, &map_a, characters).await;
    map_b.play_dishonest();
    eventually("A to look B's characters up", || async {
        a.esi.stalled_lookups() == 1
    })
    .await;
    map_a.sign_acl(true, then).await.unwrap();
    release.add_permits(10);
    (a, map_a, b, map_b)
}

#[tokio::test]
async fn a_peer_taken_off_the_acl_while_it_connects_is_refused_and_gets_that_acl() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, b, map_b) =
        acl_changed_while_connecting(&network, &dirs, &[BEE], vec![ARR]).await;
    let (addr_a, addr_b) = (address(&map_a).await, only_peer(&map_a).await);

    eventually("A to be done with the handshake", || async {
        map_a
            .peers()
            .get(&addr_b)
            .is_some_and(|p| p.state != PeerState::Connecting)
    })
    .await;
    let not_admitted = GateReason::NotAdmitted;
    assert_eq!(
        refused(&map_a, &addr_b),
        Some(RefusalReason::TheirCharactersRefused(not_admitted))
    );
    assert_eq!(verdicts_of(&map_a, &addr_b), [(BEE, Verdict::NotAdmitted)]);
    assert!(!map_a.known_peers().contains(&addr_b));

    // B learns why, with the ACL that refused it, and gets no map.
    wait_for_refusal(
        &map_b,
        &addr_a,
        RefusalReason::OurCharactersRefused(not_admitted),
    )
    .await;
    assert!(!map_b.admits(BEE), "B holds the ACL that refused it");
    assert!(matches!(map_b.state().await, Err(MemberError::Read(_))));
    a.installation.shutdown().await.unwrap();
    b.installation.shutdown().await.unwrap();
}

#[tokio::test]
async fn a_character_taken_off_the_acl_while_its_peer_connects_is_left_out_of_the_session() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, b, map_b) =
        acl_changed_while_connecting(&network, &dirs, &[BEE, CEE], vec![ARR, BEE]).await;
    map_b.set_presence(vec![online(BEE), online(CEE)]);
    converge(&[&map_a, &map_b]).await;
    let addr_b = address(&map_b).await;

    wait_until_shown(&map_a, &[BEE]).await;
    assert_eq!(
        verdicts_of(&map_a, &addr_b),
        [(BEE, Verdict::Passes), (CEE, Verdict::NotAdmitted)]
    );
    a.installation.shutdown().await.unwrap();
    b.installation.shutdown().await.unwrap();
}

#[tokio::test]
async fn a_character_taken_off_the_acl_while_it_is_looked_up_mid_session_does_not_pass() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, b) = gated_map(&network, &dirs).await;
    map_a.sign_acl(true, vec![ARR, BEE, CEE]).await.unwrap();
    let map_b = join(&b, &map_a, &[BEE]).await;
    converge(&[&map_a, &map_b]).await;
    let addr_b = address(&map_b).await;
    map_b.play_dishonest();

    // B switches CEE on: A finds it on the ACL, then waits for its lookup.
    let release = a.esi.stall_lookups();
    map_b.set_switch(CEE, true).await.unwrap();
    eventually("A to look CEE up", || async {
        a.esi.stalled_lookups() == 1
    })
    .await;
    map_a.sign_acl(true, vec![ARR, BEE]).await.unwrap();
    release.add_permits(10);

    eventually("A to have checked CEE", || async {
        verdicts_of(&map_a, &addr_b).len() == 2
    })
    .await;
    assert_eq!(
        verdicts_of(&map_a, &addr_b),
        [(BEE, Verdict::Passes), (CEE, Verdict::NotAdmitted)]
    );
    a.installation.shutdown().await.unwrap();
    b.installation.shutdown().await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn a_member_dropped_for_its_last_character_leaving_the_acl_gets_that_acl_first() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, b) = gated_map(&network, &dirs).await;
    map_a.sign_acl(true, vec![ARR, BEE]).await.unwrap();
    let map_b = join(&b, &map_a, &[BEE]).await;
    converge(&[&map_a, &map_b]).await;
    let addr_a = address(&map_a).await;
    let mut status_b = map_b.status();

    // The ACL that drops B reaches it before the `GateDrop`, so it knows
    // why without waiting to dial A again (found by #407's e2e).
    map_a.sign_acl(true, vec![ARR]).await.unwrap();
    let not_admitted = RefusalReason::OurCharactersRefused(GateReason::NotAdmitted);
    wait_for_refusal(&map_b, &addr_a, not_admitted).await;
    assert!(!map_b.admits(BEE), "B holds the ACL that dropped it");
    assert_eq!(
        next_switched_off(&mut status_b).await,
        (BEE, OffReason::NotAdmitted, true)
    );
    a.installation.shutdown().await.unwrap();
    b.installation.shutdown().await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn turning_the_acl_off_admits_the_whole_policy_again() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, b) = gated_map(&network, &dirs).await;
    map_a.sign_acl(true, vec![ARR]).await.unwrap();
    let map_b = join(&b, &map_a, &[CEE]).await;
    map_b.play_dishonest();
    let addr_a = address(&map_a).await;
    let not_admitted = RefusalReason::OurCharactersRefused(GateReason::NotAdmitted);
    wait_for_refusal(&map_b, &addr_a, not_admitted).await;

    // The ACL is off: CEE passes on the policy alone when B dials again.
    map_a.sign_acl(false, vec![ARR]).await.unwrap();
    wait_for_peer(&map_b, &addr_a, Kind::Connected).await;
    converge(&[&map_a, &map_b]).await;
    a.installation.shutdown().await.unwrap();
    b.installation.shutdown().await.unwrap();
}

#[tokio::test]
async fn switching_on_a_character_not_on_the_acl_is_refused() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, _b) = gated_map(&network, &dirs).await;
    map_a.sign_acl(true, vec![ARR, BEE]).await.unwrap();
    assert!(map_a.admits(BEE));
    assert!(!map_a.admits(CEE));
    assert!(matches!(
        map_a.set_switch(CEE, true).await,
        Err(SwitchError::NotOnAcl)
    ));
    assert!(!map_a.is_switched_on(CEE));
    map_a.set_switch(BEE, true).await.unwrap();
    // Switching off is never refused.
    map_a.sign_acl(true, vec![ARR]).await.unwrap();
    map_a.set_switch(BEE, false).await.unwrap();

    // With the ACL off, any character can be switched on again.
    map_a.sign_acl(false, vec![ARR]).await.unwrap();
    map_a.set_switch(CEE, true).await.unwrap();
    a.installation.shutdown().await.unwrap();
}

// --- Switching a gate character on and off (#436) ---

#[tokio::test]
async fn a_character_outside_the_policy_can_not_be_switched_on() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, _b) = gated_map(&network, &dirs).await;

    let refused = map_a.set_switch(OUTSIDER, true).await;

    assert!(
        matches!(refused, Err(SwitchError::NotAllowed)),
        "{refused:?}"
    );
    assert_eq!(map_a.switched_on(), [ARR]);
    a.installation.shutdown().await.unwrap();
}

#[tokio::test]
async fn a_character_that_can_not_be_checked_can_not_be_switched_on() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, _b) = gated_map(&network, &dirs).await;

    a.esi.set_esi_down(true);
    let refused = map_a.set_switch(CEE, true).await;
    assert!(
        matches!(refused, Err(SwitchError::Unverifiable)),
        "ESI is down: {refused:?}"
    );
    a.esi.set_esi_down(false);
    a.esi.world().left_out.insert(CEE);
    let refused = map_a.set_switch(CEE, true).await;
    assert!(
        matches!(refused, Err(SwitchError::Unverifiable)),
        "ESI left it out: {refused:?}"
    );
    assert_eq!(map_a.switched_on(), [ARR]);

    // Once checked, it can be, also while ESI is down again.
    a.esi.world().left_out.clear();
    map_a.set_switch(CEE, true).await.unwrap();
    map_a.set_switch(CEE, false).await.unwrap();
    a.esi.set_esi_down(true);
    a.esi.move_clock_ahead(2 * HOUR);
    map_a.set_switch(CEE, true).await.unwrap();
    assert_eq!(map_a.switched_on(), [ARR, CEE]);
    a.installation.shutdown().await.unwrap();
}

#[tokio::test]
async fn a_character_that_can_not_be_proven_can_not_be_switched_on() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, _b) = gated_map(&network, &dirs).await;

    a.esi.world().unprovable.insert(CEE);
    let refused = map_a.set_switch(CEE, true).await;
    assert!(
        matches!(refused, Err(SwitchError::Unprovable)),
        "{refused:?}"
    );
    a.esi.world().keychain_locked = true;
    let refused = map_a.set_switch(CEE, true).await;
    assert!(
        matches!(refused, Err(SwitchError::LoginsUnreadable(_))),
        "{refused:?}"
    );
    assert_eq!(map_a.switched_on(), [ARR]);

    // Neither the login nor ESI matters for switching off, or for one
    // that is on already.
    a.esi.set_esi_down(true);
    map_a.set_switch(ARR, true).await.unwrap();
    map_a.set_switch(ARR, false).await.unwrap();
    assert!(map_a.switched_on().is_empty());
    a.installation.shutdown().await.unwrap();
}

#[tokio::test]
async fn a_character_off_the_acl_is_refused_without_asking_esi() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, _b) = gated_map(&network, &dirs).await;
    map_a.sign_acl(true, vec![ARR]).await.unwrap();

    let refused = map_a.set_switch(OUTSIDER, true).await;

    assert!(matches!(refused, Err(SwitchError::NotOnAcl)), "{refused:?}");
    assert_eq!(a.esi.lookups(), 0);
    a.installation.shutdown().await.unwrap();
}

#[tokio::test]
async fn joining_with_a_character_that_may_not_be_switched_on_writes_nothing() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, b) = gated_map(&network, &dirs).await;
    b.esi.world().unprovable.insert(CEE);
    let invite = map_a.invite().await.unwrap();

    let refused = async |characters: &[u64]| {
        let joined = b.installation.join_switched_on(invite.clone(), characters);
        match joined.await.err() {
            Some(JoinError::Refused { character_id, why }) => (character_id, why),
            other => panic!("{other:?}"),
        }
    };
    let not_allowed = refused(&[BEE, OUTSIDER]).await;
    assert!(matches!(not_allowed, (OUTSIDER, SwitchError::NotAllowed)));
    let no_login = refused(&[BEE, CEE]).await;
    assert!(matches!(no_login, (CEE, SwitchError::Unprovable)));
    b.esi.world().left_out.insert(BEE);
    let left_out = refused(&[BEE]).await;
    assert!(matches!(left_out, (BEE, SwitchError::Unverifiable)));

    assert!(b.installation.members().is_empty());
    assert_eq!(
        fs::read_dir(dirs.path("b").join("maps")).unwrap().count(),
        0
    );
    a.installation.shutdown().await.unwrap();
    b.installation.shutdown().await.unwrap();
}

#[tokio::test]
async fn an_acl_change_while_a_character_is_checked_keeps_it_off() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, _b) = gated_map(&network, &dirs).await;
    map_a.sign_acl(true, vec![ARR, CEE]).await.unwrap();

    let release = a.esi.stall_lookups();
    let switching = tokio::spawn({
        let map_a = map_a.clone();
        async move { map_a.set_switch(CEE, true).await }
    });
    eventually("CEE to be looked up", || async {
        a.esi.stalled_lookups() == 1
    })
    .await;
    // The lookup holds up nothing else in the map.
    add_system(&map_a, 31000002).await;
    map_a.sign_acl(true, vec![ARR]).await.unwrap();
    release.add_permits(10);

    let refused = switching.await.unwrap();
    assert!(matches!(refused, Err(SwitchError::NotOnAcl)), "{refused:?}");
    assert_eq!(map_a.switched_on(), [ARR]);
    a.installation.shutdown().await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn failing_characters_are_switched_off_with_nobody_reading_the_status_stream() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, b) = gated_map(&network, &dirs).await;
    map_a.sign_acl(true, vec![ARR, BEE, CEE]).await.unwrap();
    let map_b = join(&b, &map_a, &[BEE, CEE]).await;
    converge(&[&map_a, &map_b]).await;

    map_a.sign_acl(true, vec![ARR, BEE]).await.unwrap();
    eventually("CEE to be switched off", || async {
        map_b.switched_on() == [BEE]
    })
    .await;
    b.esi.set_affiliation(BEE, OTHER_CORP, None);
    wait_one_recheck(&[&b]).await;
    eventually("BEE to be switched off", || async {
        map_b.switched_on().is_empty()
    })
    .await;

    // On disk too.
    let map_id = map_b.map_id();
    b.installation.shutdown().await.unwrap();
    let b = Node::open(&network, &dirs, "b").await;
    let map_b = b.installation.member(map_id).unwrap();
    assert!(map_b.switched_on().is_empty());
    a.installation.shutdown().await.unwrap();
    b.installation.shutdown().await.unwrap();
}

#[tokio::test]
async fn a_character_off_the_acl_is_switched_off_when_the_map_starts() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, _b) = gated_map(&network, &dirs).await;
    map_a.set_switch(CEE, true).await.unwrap();
    // As when the app closes before it could switch CEE off.
    map_a.play_dishonest();
    map_a.sign_acl(true, vec![ARR]).await.unwrap();
    a.installation.shutdown().await.unwrap();

    let a = Node::open(&network, &dirs, "a").await;
    let map_a = a.installation.member(map_a.map_id()).unwrap();
    eventually("CEE to be switched off", || async {
        map_a.switched_on() == [ARR]
    })
    .await;
    // Before anything followed the status stream: the first to do so still
    // hears of it.
    assert_eq!(
        next_switched_off(&mut map_a.status()).await,
        (CEE, OffReason::NotAdmitted, false)
    );
    a.installation.shutdown().await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn a_character_that_can_not_be_checked_any_more_stays_switched_on() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, b, map_b) = connected(&network, &dirs, &[BEE]).await;

    // Past the grace period.
    b.esi.set_esi_down(true);
    a.esi.move_clock_ahead(25 * HOUR);
    b.esi.move_clock_ahead(25 * HOUR);
    tokio::time::sleep(2 * HOUR).await;

    assert!(b.esi.failed_lookups() > 0);
    assert_eq!(map_b.switched_on(), [BEE]);
    drop(map_a);
    a.installation.shutdown().await.unwrap();
    b.installation.shutdown().await.unwrap();
}

#[cfg(unix)]
#[tokio::test(start_paused = true)]
async fn a_switch_off_that_can_not_be_saved_is_tried_again_at_the_next_recheck() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, _b) = gated_map(&network, &dirs).await;
    map_a.set_switch(CEE, true).await.unwrap();
    let mut status = map_a.status();

    let blocker = block_map_json(&dirs, "a");
    map_a.sign_acl(true, vec![ARR]).await.unwrap_err();
    common::next_matching(&mut status, "the failure to be reported", |s| {
        matches!(s, Status::CharacterNotSwitchedOff { .. })
    })
    .await;

    fs::remove_dir(&blocker).unwrap();
    wait_one_recheck(&[&a]).await;
    assert_eq!(
        next_switched_off(&mut status).await,
        (CEE, OffReason::NotAdmitted, false)
    );
    assert_eq!(map_a.switched_on(), [ARR]);
    a.installation.shutdown().await.unwrap();
}

#[cfg(unix)]
#[tokio::test]
async fn a_switch_off_that_can_not_be_saved_is_reported_and_tried_again() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, _b) = gated_map(&network, &dirs).await;
    map_a.set_switch(CEE, true).await.unwrap();
    let mut status = map_a.status();

    let blocker = block_map_json(&dirs, "a");
    // In force, though it can't be saved either.
    map_a.sign_acl(true, vec![ARR]).await.unwrap_err();
    let failed = common::next_matching(&mut status, "the failure to be reported", |s| {
        matches!(s, Status::CharacterNotSwitchedOff { .. })
    })
    .await;
    assert!(
        matches!(
            failed,
            Status::CharacterNotSwitchedOff {
                character_id: CEE,
                why: OffReason::NotAdmitted,
                ..
            }
        ),
        "{failed:?}"
    );
    assert_eq!(map_a.switched_on(), [ARR, CEE]);

    fs::remove_dir(&blocker).unwrap();
    map_a.sign_acl(true, vec![ARR, BEE]).await.unwrap();
    assert_eq!(
        next_switched_off(&mut status).await,
        (CEE, OffReason::NotAdmitted, false)
    );
    a.installation.shutdown().await.unwrap();
}

// --- Editing the ACL (ADR 0018, #405) ---

/// The ACL in force in `member`'s map: whether it is on, and its characters.
fn acl_in_force(member: &Member) -> Option<(bool, Vec<u64>)> {
    let roles = member.roles()?;
    let acl = roles.acl()?;
    Some((acl.enabled(), acl.character_ids().to_vec()))
}

/// Logs ARR in on A and waits for it on A's map's roster under A's address.
async fn arr_on_the_roster(a: &Node, map_a: &Member) {
    let arr = polarized_runtime::Character {
        id: ARR,
        name: "Arr".to_owned(),
    };
    a.installation
        .update_characters(move |list| list.push(arr))
        .await
        .unwrap();
    // The roster is written when a switch changes.
    map_a.set_switch(ARR, false).await.unwrap();
    map_a.set_switch(ARR, true).await.unwrap();
    let me = address(map_a).await;
    eventually("ARR to be on A's roster", || async {
        let roster = map_a.state().await.unwrap().roster;
        roster
            .iter()
            .any(|e| e.character_id == ARR && e.member == me.as_str())
    })
    .await;
}

#[tokio::test]
async fn the_owner_edits_the_acl_one_change_at_a_time_on_top_of_the_one_in_force() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, _b) = gated_map(&network, &dirs).await;
    arr_on_the_roster(&a, &map_a).await;

    map_a.edit_acl(AclEdit::Add(ARR)).await.unwrap();
    assert_eq!(acl_in_force(&map_a), Some((false, vec![ARR])));
    map_a.edit_acl(AclEdit::SetEnabled(true)).await.unwrap();
    map_a.edit_acl(AclEdit::Add(BEE)).await.unwrap();
    map_a.edit_acl(AclEdit::Add(CEE)).await.unwrap();
    map_a.edit_acl(AclEdit::Remove(BEE)).await.unwrap();
    assert_eq!(acl_in_force(&map_a), Some((true, vec![ARR, CEE])));
    assert_eq!(acl_version(&map_a), Some(5));

    // An edit that changes nothing signs nothing.
    map_a.edit_acl(AclEdit::Add(CEE)).await.unwrap();
    assert_eq!(acl_version(&map_a), Some(5));
    a.installation.shutdown().await.unwrap();
}

#[tokio::test]
async fn an_edit_that_would_leave_none_of_the_signers_characters_on_the_acl_is_refused() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, _b) = gated_map(&network, &dirs).await;
    arr_on_the_roster(&a, &map_a).await;

    // ARR is A's only character on the roster.
    assert!(matches!(
        map_a.edit_acl(AclEdit::SetEnabled(true)).await,
        Err(SignError::LocksYouOut)
    ));
    map_a.edit_acl(AclEdit::Add(BEE)).await.unwrap();
    assert!(matches!(
        map_a.edit_acl(AclEdit::SetEnabled(true)).await,
        Err(SignError::LocksYouOut)
    ));
    map_a.edit_acl(AclEdit::Add(ARR)).await.unwrap();
    map_a.edit_acl(AclEdit::SetEnabled(true)).await.unwrap();
    assert!(matches!(
        map_a.edit_acl(AclEdit::Remove(ARR)).await,
        Err(SignError::LocksYouOut)
    ));
    assert_eq!(acl_in_force(&map_a), Some((true, vec![ARR, BEE])));

    // While it is off, taking them off locks nobody out.
    map_a.edit_acl(AclEdit::SetEnabled(false)).await.unwrap();
    map_a.edit_acl(AclEdit::Remove(ARR)).await.unwrap();
    assert_eq!(acl_in_force(&map_a), Some((false, vec![BEE])));
    a.installation.shutdown().await.unwrap();
}

/// A's map, with ARR switched on but its login never saved, so that it isn't
/// on the roster, though A's address is known.
async fn arr_switched_on_only(network: &MemoryNetwork, dirs: &Dirs) -> (Node, Member) {
    let (a, map_a, _b) = gated_map(network, dirs).await;
    address(&map_a).await;
    assert_eq!(map_a.switched_on(), [ARR]);
    assert!(map_a.state().await.unwrap().roster.is_empty());
    (a, map_a)
}

#[tokio::test]
async fn a_character_switched_on_counts_as_the_signers_before_it_is_on_the_roster() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a) = arr_switched_on_only(&network, &dirs).await;

    map_a.edit_acl(AclEdit::Add(ARR)).await.unwrap();
    map_a.edit_acl(AclEdit::SetEnabled(true)).await.unwrap();
    assert_eq!(acl_in_force(&map_a), Some((true, vec![ARR])));
    a.installation.shutdown().await.unwrap();
}

#[tokio::test]
async fn a_character_switched_on_counts_as_the_signers_while_its_address_isnt_known() {
    let dirs = Dirs::new();
    // Offline, the map's service never starts, so it never has an address.
    let installation = Installation::open_with_gate(dirs.path("a"), Offline, FakeEsi::new())
        .await
        .unwrap();
    let map = installation
        .create_gated_map_for(name("Chain"), policy(), &[ARR])
        .await
        .unwrap();

    map.edit_acl(AclEdit::Add(ARR)).await.unwrap();
    map.edit_acl(AclEdit::SetEnabled(true)).await.unwrap();
    assert_eq!(acl_in_force(&map), Some((true, vec![ARR])));
    installation.shutdown().await.unwrap();
}

#[tokio::test]
async fn taking_the_signers_last_character_off_the_acl_is_refused_before_it_is_on_the_roster() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a) = arr_switched_on_only(&network, &dirs).await;
    map_a.sign_acl(true, vec![ARR]).await.unwrap();

    assert!(matches!(
        map_a.edit_acl(AclEdit::Remove(ARR)).await,
        Err(SignError::LocksYouOut)
    ));
    assert_eq!(acl_in_force(&map_a), Some((true, vec![ARR])));
    a.installation.shutdown().await.unwrap();
}

#[tokio::test]
async fn a_character_on_the_roster_still_counts_as_the_signers_when_switched_off() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, _b) = gated_map(&network, &dirs).await;
    arr_on_the_roster(&a, &map_a).await;
    map_a.set_switch(ARR, false).await.unwrap();

    map_a.edit_acl(AclEdit::Add(ARR)).await.unwrap();
    map_a.edit_acl(AclEdit::SetEnabled(true)).await.unwrap();
    assert!(matches!(
        map_a.edit_acl(AclEdit::Remove(ARR)).await,
        Err(SignError::LocksYouOut)
    ));
    assert_eq!(acl_in_force(&map_a), Some((true, vec![ARR])));
    a.installation.shutdown().await.unwrap();
}

#[tokio::test]
async fn only_the_owner_or_a_manager_can_edit_the_acl() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, b) = gated_map(&network, &dirs).await;
    let map_b = join(&b, &map_a, &[BEE]).await;
    converge(&[&map_a, &map_b]).await;
    assert!(matches!(
        map_b.edit_acl(AclEdit::Add(BEE)).await,
        Err(SignError::NotPermitted)
    ));
    a.installation.shutdown().await.unwrap();
    b.installation.shutdown().await.unwrap();
}

/// A manager key held outside any installation, made a manager by `owner`,
/// whose ACLs win a tie at the same version against `owner`'s if `wins`.
async fn outside_manager(owner: &Member, wins: bool) -> polarized_core::SigningKey {
    let owner_key = owner.own_signing_key().unwrap().to_bytes();
    let key = std::iter::repeat_with(polarized_core::SigningKey::generate)
        .find(|k| (k.public().to_bytes() > owner_key) == wins)
        .unwrap();
    owner.sign_managers(vec![key.public()]).await.unwrap();
    key
}

/// What `member` holds, with an ACL signed by `key` added.
fn with_roles(
    member: &Member,
    key: &polarized_core::SigningKey,
    version: u64,
    enabled: bool,
    ids: Vec<u64>,
) -> polarized_core::RoleSnapshots {
    let mut snapshots = member.role_snapshots().unwrap();
    let acl = polarized_core::Acl::sign(key, version, enabled, ids).unwrap();
    snapshots.insert(polarized_core::Snapshot::Acl(acl));
    snapshots
}

#[tokio::test]
async fn an_edit_that_loses_the_tie_break_is_applied_again_on_top_of_the_winner() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, _b) = gated_map(&network, &dirs).await;
    arr_on_the_roster(&a, &map_a).await;
    let manager = outside_manager(&map_a, true).await;
    map_a.edit_acl(AclEdit::Add(ARR)).await.unwrap();
    map_a.edit_acl(AclEdit::Add(BEE)).await.unwrap();

    // The other manager added CEE to version 1 while A added BEE.
    let theirs = with_roles(&map_a, &manager, 2, false, vec![ARR, CEE]);
    assert!(map_a.insert_snapshots(&theirs).await.unwrap());

    assert_eq!(acl_in_force(&map_a), Some((false, vec![ARR, BEE, CEE])));
    assert_eq!(acl_version(&map_a), Some(3));
    assert_eq!(
        map_a.roles().unwrap().acl().unwrap().signer(),
        map_a.own_signing_key().unwrap()
    );
    a.installation.shutdown().await.unwrap();
}

#[tokio::test]
async fn an_edit_applied_again_counts_a_character_switched_on_but_not_on_the_roster() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a) = arr_switched_on_only(&network, &dirs).await;
    let manager = outside_manager(&map_a, true).await;
    map_a.edit_acl(AclEdit::Add(ARR)).await.unwrap();
    map_a.edit_acl(AclEdit::SetEnabled(true)).await.unwrap();

    // The other manager added CEE to version 1 while A turned it on.
    let theirs = with_roles(&map_a, &manager, 2, false, vec![ARR, CEE]);
    assert!(map_a.insert_snapshots(&theirs).await.unwrap());

    assert_eq!(acl_in_force(&map_a), Some((true, vec![ARR, CEE])));
    assert_eq!(acl_version(&map_a), Some(3));
    a.installation.shutdown().await.unwrap();
}

#[tokio::test]
async fn an_edit_that_wins_the_tie_break_or_is_built_on_is_not_applied_again() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, _b) = gated_map(&network, &dirs).await;
    arr_on_the_roster(&a, &map_a).await;
    let loser = outside_manager(&map_a, false).await;
    map_a.edit_acl(AclEdit::Add(ARR)).await.unwrap();
    map_a.edit_acl(AclEdit::Add(BEE)).await.unwrap();

    // A's version 2 wins: nothing is signed again.
    let theirs = with_roles(&map_a, &loser, 2, false, vec![ARR, CEE]);
    map_a.insert_snapshots(&theirs).await.unwrap();
    assert_eq!(acl_in_force(&map_a), Some((false, vec![ARR, BEE])));
    assert_eq!(acl_version(&map_a), Some(2));

    // A later version that takes BEE off again is a deliberate edit.
    let later = with_roles(&map_a, &loser, 3, false, vec![ARR]);
    map_a.insert_snapshots(&later).await.unwrap();
    assert_eq!(acl_in_force(&map_a), Some((false, vec![ARR])));
    assert_eq!(acl_version(&map_a), Some(3));
    a.installation.shutdown().await.unwrap();
}

// --- A member with no character switched on still fetches snapshots (ADR 0018, #410) ---

/// A and B share a map whose ACL lists BEE, B with BEE switched on; then
/// A takes BEE off and B switches it off. A has forgotten B.
async fn taken_off_the_acl(network: &MemoryNetwork, dirs: &Dirs) -> (Node, Member, Node, Member) {
    let (a, map_a, b) = gated_map(network, dirs).await;
    map_a.sign_acl(true, vec![ARR, BEE]).await.unwrap();
    let map_b = join(&b, &map_a, &[BEE]).await;
    converge(&[&map_a, &map_b]).await;
    let addr_b = address(&map_b).await;
    let mut status_b = map_b.status();
    map_a.sign_acl(true, vec![ARR]).await.unwrap();
    next_switched_off(&mut status_b).await;
    eventually("A to forget B", || async {
        !map_a.known_peers().contains(&addr_b)
    })
    .await;
    assert!(!map_b.admits(BEE));
    (a, map_a, b, map_b)
}

#[tokio::test(start_paused = true)]
async fn a_member_taken_off_the_acl_learns_it_was_let_back_in_within_one_fetch_and_switches_on() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, b, map_b) = taken_off_the_acl(&network, &dirs).await;
    let addr_a = address(&map_a).await;

    // A manager lets BEE back in; nothing reaches B until it fetches.
    map_a.sign_acl(true, vec![ARR, BEE]).await.unwrap();
    tokio::time::sleep(ROLES_FETCH_INTERVAL + REDIAL_INTERVAL).await;
    assert!(map_b.admits(BEE), "B fetched the new ACL");

    map_b.set_switch(BEE, true).await.unwrap();
    wait_for_peer(&map_b, &addr_a, Kind::Connected).await;
    converge(&[&map_a, &map_b]).await;
    a.installation.shutdown().await.unwrap();
    b.installation.shutdown().await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn fetching_snapshots_syncs_nothing_and_leaves_no_trace_on_the_peer() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, b, map_b) = taken_off_the_acl(&network, &dirs).await;
    let addr_b = address(&map_b).await;
    tokio::time::sleep(ROLES_FETCH_INTERVAL + REDIAL_INTERVAL).await;
    let before = map_json(&dirs, "a");
    let (dials_a, dials_b) = (a.transport.dials(), b.transport.dials());
    add_system(&map_a, 31000002).await;

    tokio::time::sleep(ROLES_FETCH_INTERVAL * 3).await;
    // B dialed A only on the slow schedule, to fetch.
    let fetches = b.transport.dials() - dials_b;
    assert!((2..=4).contains(&fetches), "{fetches} fetches");
    assert_eq!(a.transport.dials(), dials_a, "A never dialed B");
    assert_eq!(systems(&map_b).await, [31000001], "nothing synced");
    // A never took B back as a known or dropped peer, and wrote nothing.
    assert!(!map_a.known_peers().contains(&addr_b));
    assert!(map_a.dropped_peers().is_empty());
    assert!(!map_a.peers().contains_key(&addr_b), "{:?}", map_a.peers());
    assert_eq!(map_json(&dirs, "a"), before);
    a.installation.shutdown().await.unwrap();
    b.installation.shutdown().await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn in_a_map_without_an_owner_key_a_member_with_no_character_switched_on_never_dials() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a) = old_gated_map(&network, &dirs).await;
    let b = Node::open(&network, &dirs, "b").await;
    let map_b = join(&b, &map_a, &[BEE]).await;
    converge(&[&map_a, &map_b]).await;

    map_b.set_switch(BEE, false).await.unwrap();
    let dials = b.transport.dials();
    tokio::time::sleep(ROLES_FETCH_INTERVAL * 3).await;
    assert_eq!(b.transport.dials(), dials);
    a.installation.shutdown().await.unwrap();
    b.installation.shutdown().await.unwrap();
}

/// A gate token for `character` that expires `lasts` from now by `esi`'s
/// clock.
fn token(esi: &FakeEsi, character: u64, lasts: Duration) -> String {
    let exp = (esi.wall_clock() + lasts)
        .duration_since(UNIX_EPOCH)
        .unwrap();
    format!("gate:{character}:{}", exp.as_secs())
}

#[tokio::test(start_paused = true)]
async fn gate_messages_and_signed_snapshots_count_towards_the_message_cap() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, _b) = gated_map(&network, &dirs).await;
    let tokens = vec![token(&a.esi, BEE, TOKEN_LIFETIME)];
    let mut peer = FakePeer::connect_with(&network, &map_a, "fake", tokens).await;
    wait_for_peer(&map_a, &peer.addr, Kind::Connected).await;

    // Neither changes anything. Either kind alone is within the burst.
    let started = tokio::time::Instant::now();
    let nobody = PeerMsg::GateForget { character_id: 1 };
    let nothing = PeerMsg::Roles { entries: vec![] };
    for _ in 0..90 {
        peer.send_msg(&nobody).await;
        peer.send_msg(&nothing).await;
    }
    peer.send_presence(vec![online(BEE)]).await;
    wait_until_shown(&map_a, &[BEE]).await;
    // The 81st message after a burst of 100, at 20 a second.
    let took = started.elapsed().as_millis();
    assert!((4_000..4_200).contains(&took), "{took} ms");
    a.installation.shutdown().await.unwrap();
}

/// The peer whose report of character `id` `member` shows.
fn shown_from(member: &Member, id: u64) -> Option<polarized_runtime::OnionAddr> {
    let presence = member.presence();
    let presence = presence.borrow();
    let shown = presence.iter().find(|c| c.character.character_id == id);
    shown.map(|c| c.peer.clone())
}

#[tokio::test(start_paused = true)]
async fn a_character_that_stops_passing_for_one_peer_is_still_shown_from_another() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, _b) = gated_map(&network, &dirs).await;
    let tokens = || {
        vec![
            token(&a.esi, BEE, TOKEN_LIFETIME),
            token(&a.esi, CEE, TOKEN_LIFETIME),
        ]
    };
    let mut pc = FakePeer::connect_with(&network, &map_a, "pc", tokens()).await;
    let mut laptop = FakePeer::connect_with(&network, &map_a, "laptop", tokens()).await;
    pc.send_presence(vec![online(BEE)]).await;
    wait_until_shown(&map_a, &[BEE]).await;
    tokio::time::sleep(Duration::from_secs(2)).await;
    laptop
        .send_presence(vec![
            CharacterPresence {
                system: Reported::Known(SystemId(31000005)),
                ..online(BEE)
            },
            online(CEE),
        ])
        .await;
    wait_until_shown(&map_a, &[BEE, CEE]).await;
    assert_eq!(shown_from(&map_a, BEE), Some(laptop.addr.clone()));

    // The laptop switches BEE off.
    let forget = PeerMsg::GateForget { character_id: BEE };
    laptop.send_msg(&forget).await;
    eventually("BEE to be shown from the PC", || async {
        shown_from(&map_a, BEE) == Some(pc.addr.clone())
    })
    .await;
    assert_eq!(shown_from(&map_a, CEE), Some(laptop.addr.clone()));
    a.installation.shutdown().await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn a_character_that_passes_again_does_not_undo_another_peers_newer_change() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, _b) = gated_map(&network, &dirs).await;
    let tokens = |bee| vec![token(&a.esi, BEE, bee), token(&a.esi, CEE, TOKEN_LIFETIME)];
    let soon = tokens(Duration::from_secs(10));
    let mut laptop = FakePeer::connect_with(&network, &map_a, "laptop", soon).await;
    let mut pc = FakePeer::connect_with(&network, &map_a, "pc", tokens(TOKEN_LIFETIME)).await;

    laptop.send_presence(vec![online(BEE), online(CEE)]).await;
    wait_until_shown(&map_a, &[BEE, CEE]).await;
    tokio::time::sleep(Duration::from_secs(2)).await;
    pc.send_presence(vec![CharacterPresence {
        system: Reported::Known(SystemId(31000005)),
        ..online(BEE)
    }])
    .await;
    eventually("BEE to be shown from the PC", || async {
        shown_from(&map_a, BEE) == Some(pc.addr.clone())
    })
    .await;

    // The laptop's token for BEE lapses, and is renewed late.
    let passes = |id| (id, Verdict::Passes);
    tokio::time::sleep(Duration::from_secs(12) + SKEW).await;
    assert_eq!(verdicts_of(&map_a, &laptop.addr), [passes(CEE)]);
    let token = token(&a.esi, BEE, TOKEN_LIFETIME);
    laptop.send_msg(&PeerMsg::GateToken { token }).await;
    eventually("the laptop's BEE to pass again", || async {
        verdicts_of(&map_a, &laptop.addr) == [passes(BEE), passes(CEE)]
    })
    .await;
    settle().await;
    assert_eq!(shown_from(&map_a, BEE), Some(pc.addr.clone()));

    // Once the PC is gone, the laptop's report is all there is.
    let pc_addr = pc.addr.clone();
    drop(pc);
    wait_for_peer(&map_a, &pc_addr, Kind::Unreachable).await;
    assert_eq!(shown_from(&map_a, BEE), Some(laptop.addr.clone()));
    a.installation.shutdown().await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn a_token_lapses_on_time_while_its_peer_is_slowed_down() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, _b) = gated_map(&network, &dirs).await;
    let lasts = Duration::from_secs(30);
    let tokens = vec![token(&a.esi, BEE, lasts)];
    let shown_at = tokio::time::Instant::now();
    let mut peer = FakePeer::connect_with(&network, &map_a, "fake", tokens).await;
    wait_for_peer(&map_a, &peer.addr, Kind::Connected).await;
    let mut status = map_a.status();

    // More than A takes in that time, all of it there to be read.
    for _ in 0..4_000 {
        peer.send_msg(&PeerMsg::GateForget { character_id: 1 })
            .await;
    }
    let dropped = dropped_within(&mut status, Duration::from_secs(120)).await;
    assert!(matches!(
        dropped,
        Some(Status::PeerDropped {
            reason: GateReason::BadToken,
            ..
        })
    ));
    let lapsed = shown_at.elapsed();
    let on_time = lasts + SKEW;
    // `exp` is in whole seconds.
    assert!(
        lapsed + Duration::from_secs(1) >= on_time && lapsed <= on_time + Duration::from_secs(1),
        "{lapsed:?}"
    );
    a.installation.shutdown().await.unwrap();
}

// --- A member that is disconnecting still hears that it was refused (#562) ---

/// A, with ARR switched on for a map whose ACL is on, connected to a peer
/// driven by hand that shows a token for BEE.
async fn driven_peer(network: &MemoryNetwork, dirs: &Dirs) -> (Node, Member, FakePeer) {
    let (a, map_a, _b) = gated_map(network, dirs).await;
    map_a.sign_acl(true, vec![ARR, BEE]).await.unwrap();
    let tokens = vec![token(&a.esi, BEE, TOKEN_LIFETIME)];
    let peer = FakePeer::connect_with(network, &map_a, "fake", tokens).await;
    wait_for_peer(&map_a, &peer.addr, Kind::Connected).await;
    (a, map_a, peer)
}

/// Lets everything there is to do happen: with the clock paused, time only
/// moves on once every task waits.
async fn settle() {
    tokio::time::sleep(Duration::from_millis(100)).await;
}

#[tokio::test(start_paused = true)]
async fn a_member_that_switches_its_last_character_off_for_a_new_acl_still_learns_who_refused_it() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, mut peer) = driven_peer(&network, &dirs).await;
    let manager = outside_manager(&map_a, true).await;
    let mut status = map_a.status();

    // A gets the ACL that takes ARR off, and has switched ARR off before the
    // peer's `GateDrop` comes.
    let entries = with_roles(&map_a, &manager, 9, true, vec![BEE]).to_entries();
    peer.send_msg(&PeerMsg::Roles { entries }).await;
    assert_eq!(
        next_switched_off(&mut status).await,
        (ARR, OffReason::NotAdmitted, true)
    );
    settle().await;
    let gate_drop = PeerMsg::GateDrop(GateReason::NotAdmitted);
    let _ = polarized_net::write_msg(&mut peer.writer, &gate_drop).await;
    let addr = peer.addr.clone();
    drop(peer);

    settle().await;
    assert_eq!(
        refused(&map_a, &addr),
        Some(RefusalReason::OurCharactersRefused(GateReason::NotAdmitted))
    );
    a.installation.shutdown().await.unwrap();
}

/// Whether `peer` is sent a `GateDrop` before the member hangs up.
async fn hears_gate_drop(peer: &mut FakePeer) -> Option<GateReason> {
    loop {
        match peer.reader.read().await {
            Ok(PeerMsg::GateDrop(reason)) => return Some(reason),
            Ok(_) => {}
            Err(_) => return None,
        }
    }
}

#[tokio::test(start_paused = true)]
async fn a_peer_that_switches_off_for_a_new_acl_before_its_gate_drop_is_out_still_gets_it() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, mut peer) = driven_peer(&network, &dirs).await;
    let tokens = vec![token(&a.esi, CEE, TOKEN_LIFETIME)];
    map_a.sign_acl(true, vec![ARR, BEE, CEE]).await.unwrap();
    let other = FakePeer::connect_with(&network, &map_a, "other", tokens).await;
    wait_for_peer(&map_a, &other.addr, Kind::Connected).await;

    let mut status = map_a.status();

    // A's network task waits for the disk, to end another peer's session. So
    // the session sends the new ACL, but isn't told yet to drop the peer.
    let stall = map_a.stall_files().await;
    drop(other);
    for _ in 0..1_000 {
        tokio::task::yield_now().await;
    }
    let signing = tokio::spawn({
        let map_a = map_a.clone();
        async move { map_a.sign_acl(true, vec![ARR, CEE]).await }
    });
    while !signing.is_finished() && map_a.admits(BEE) {
        tokio::task::yield_now().await;
    }
    peer.send_msg(&PeerMsg::GateForget { character_id: BEE })
        .await;

    let not_admitted = GateReason::NotAdmitted;
    assert_eq!(hears_gate_drop(&mut peer).await, Some(not_admitted));
    drop(stall);
    signing.await.unwrap().unwrap();
    eventually("A to forget the peer", || async {
        !map_a.known_peers().contains(&peer.addr)
    })
    .await;
    assert_eq!(drops(&mut status), [not_admitted]);
    a.installation.shutdown().await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn a_slow_disk_does_not_lose_the_gate_drop_of_a_peer_that_has_hung_up() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, mut peer) = driven_peer(&network, &dirs).await;
    let manager = outside_manager(&map_a, true).await;
    settle().await;

    // A takes long to save the new ACL, and finds out meanwhile, on its next
    // write, that the peer has hung up.
    let stall = map_a.stall_files().await;
    let entries = with_roles(&map_a, &manager, 9, true, vec![BEE]).to_entries();
    peer.send_msg(&PeerMsg::Roles { entries }).await;
    peer.send_msg(&PeerMsg::GateDrop(GateReason::NotAdmitted))
        .await;
    let addr = peer.addr.clone();
    drop(peer);
    map_a.set_presence(vec![online(ARR)]);
    // (The clock doesn't move on by itself during file I/O.)
    for _ in 0..30 {
        tokio::time::advance(Duration::from_secs(1)).await;
        for _ in 0..100 {
            tokio::task::yield_now().await;
        }
    }
    drop(stall);

    wait_for_refusal(
        &map_a,
        &addr,
        RefusalReason::OurCharactersRefused(GateReason::NotAdmitted),
    )
    .await;
    a.installation.shutdown().await.unwrap();
}

/// A dials B over a connection on which bytes take a second.
async fn slow_connection(network: &MemoryNetwork, dirs: &Dirs) -> (Node, Member, Node, Member) {
    let (a, map_a, b) = gated_map(network, dirs).await;
    let map_b = join(&b, &map_a, &[BEE]).await;
    converge(&[&map_a, &map_b]).await;
    let addr_b = address(&map_b).await;
    a.transport.set_latency(Duration::from_secs(1));
    b.transport.set_blocked(true);
    b.transport.cut();
    wait_for_peer(&map_a, &addr_b, Kind::Unreachable).await;
    wait_for_peer(&map_a, &addr_b, Kind::Connected).await;
    converge(&[&map_a, &map_b]).await;
    tokio::time::sleep(Duration::from_secs(5)).await;
    (a, map_a, b, map_b)
}

#[tokio::test(start_paused = true)]
async fn a_member_that_is_disconnecting_takes_no_more_edits() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, b, map_b) = slow_connection(&network, &dirs).await;
    let addr_b = address(&map_b).await;
    let before = systems(&map_a).await;

    // B's edit is on its way when A, which has switched off, hears nothing
    // but B's last words.
    map_a.set_switch(ARR, false).await.unwrap();
    add_system(&map_b, 31000002).await;
    tokio::time::sleep(Duration::from_millis(900)).await;
    assert!(common::peer_is(&map_a, &addr_b, Kind::Connected));
    wait_for_peer(&map_a, &addr_b, Kind::Unreachable).await;
    assert_eq!(systems(&map_a).await, before);
    a.installation.shutdown().await.unwrap();
    b.installation.shutdown().await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn a_member_back_with_a_character_while_it_is_disconnecting_reconnects_at_once() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, b, map_b) = slow_connection(&network, &dirs).await;
    let addr_b = address(&map_b).await;

    map_a.set_switch(ARR, false).await.unwrap();
    settle().await;
    assert!(common::peer_is(&map_a, &addr_b, Kind::Connected));
    map_a.set_switch(ARR, true).await.unwrap();
    let on = tokio::time::Instant::now();
    wait_for_peer(&map_a, &addr_b, Kind::Unreachable).await;
    wait_for_peer(&map_a, &addr_b, Kind::Connected).await;
    assert!(on.elapsed() < REDIAL_INTERVAL / 2, "{:?}", on.elapsed());
    add_system(&map_b, 31000002).await;
    converge(&[&map_a, &map_b]).await;
    a.installation.shutdown().await.unwrap();
    b.installation.shutdown().await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn a_peer_that_never_answers_a_goodbye_is_given_up_on_within_seconds() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, peer) = driven_peer(&network, &dirs).await;

    map_a.set_switch(ARR, false).await.unwrap();
    tokio::time::sleep(Duration::from_secs(6)).await;
    assert!(common::peer_is(&map_a, &peer.addr, Kind::Unreachable));
    a.installation.shutdown().await.unwrap();
}

// --- Only the owner and the managers change the homes (ADR 0018, #465) ---

const HOME: SystemId = SystemId(31000001);
const SECOND: SystemId = SystemId(31000002);
const THIRD: SystemId = SystemId(31000003);

/// The homes in force in `member`'s map.
async fn homes(member: &Member) -> Vec<SystemId> {
    let homes = member.state().await.unwrap().homes;
    homes.map(Vec::from).unwrap_or_default()
}

/// Waits until every member's homes are `expected`, in that order.
async fn wait_for_homes(members: &[&Member], expected: &[SystemId]) {
    eventually(&format!("the homes to be {expected:?}"), || async {
        for member in members {
            if homes(member).await != expected {
                return false;
            }
        }
        true
    })
    .await;
}

/// Who signed the homes in force in `member`'s map.
fn homes_signer(member: &Member) -> Option<polarized_core::SigningPublicKey> {
    Some(member.roles()?.homes()?.signer())
}

/// Makes `managers` the map's managers and waits until each knows.
async fn make_managers(owner: &Member, managers: &[&Member]) {
    let keys: Vec<_> = managers
        .iter()
        .map(|m| m.own_signing_key().unwrap())
        .collect();
    owner.sign_managers(keys).await.unwrap();
    for manager in managers {
        eventually("a member to become a manager", || async {
            manager.may_edit_homes()
        })
        .await;
    }
}

/// Waits until every member sees that the ownership chain forked.
async fn wait_for_fork(members: &[&Member]) {
    eventually("the fork to show", || async {
        members.iter().all(|m| {
            matches!(
                m.roles().unwrap().ownership(),
                polarized_core::Ownership::Forked(_)
            )
        })
    })
    .await;
}

fn is_not_permitted<T>(result: Result<T, MemberError>) -> bool {
    matches!(result, Err(MemberError::Homes(HomesRefused::NotPermitted)))
}

#[tokio::test]
async fn the_owner_and_a_manager_change_the_homes_and_every_member_sees_it() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, b) = gated_map(&network, &dirs).await;
    assert_eq!(map_a.roles().unwrap().homes().unwrap().homes(), []);
    map_a.add_home(HOME, Timestamp(1)).await.unwrap();
    let map_b = join(&b, &map_a, &[BEE]).await;
    converge(&[&map_a, &map_b]).await;
    assert_eq!(homes(&map_b).await, [HOME]);

    make_managers(&map_a, &[&map_b]).await;
    // Not on the map yet: adding a home still adds its system.
    map_b.add_home(SECOND, Timestamp(2)).await.unwrap();
    wait_for_homes(&[&map_a, &map_b], &[HOME, SECOND]).await;
    converge(&[&map_a, &map_b]).await;
    assert!(map_a.state().await.unwrap().systems.contains_key(&SECOND));

    assert!(map_b.remove_home(HOME).await.unwrap().is_ok());
    wait_for_homes(&[&map_a, &map_b], &[SECOND]).await;
    assert!(
        map_a.remove_home(SECOND).await.unwrap().is_err(),
        "the only home stays"
    );
    assert_eq!(homes(&map_a).await, [SECOND]);
    // Each change reaches the document too, for old clients.
    eventually("the document to have the homes", || async {
        map_a.document_homes().await.unwrap() == [SECOND]
            && map_b.document_homes().await.unwrap() == [SECOND]
    })
    .await;
    a.installation.shutdown().await.unwrap();
    b.installation.shutdown().await.unwrap();
}

// D23 of #745.
#[tokio::test]
async fn undoing_a_removed_signed_home_signs_a_new_list_that_peers_accept() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, b) = gated_map(&network, &dirs).await;
    let map_b = join(&b, &map_a, &[BEE]).await;
    converge(&[&map_a, &map_b]).await;
    make_managers(&map_a, &[&map_b]).await;
    map_a.add_home(HOME, Timestamp(1)).await.unwrap();
    map_a.add_home(SECOND, Timestamp(1)).await.unwrap();
    wait_for_homes(&[&map_b], &[HOME, SECOND]).await;
    let removed = map_b.remove_home(HOME).await.unwrap().unwrap().unwrap();
    wait_for_homes(&[&map_a, &map_b], &[SECOND]).await;
    map_a.add_home(THIRD, Timestamp(1)).await.unwrap();
    wait_for_homes(&[&map_b], &[SECOND, THIRD]).await;

    map_b.undo_remove_home(removed).await.unwrap();

    wait_for_homes(&[&map_a, &map_b], &[SECOND, THIRD, HOME]).await;
    assert_eq!(homes_signer(&map_a), map_b.own_signing_key());

    // Again it does nothing, as HOME is a home by now.
    let version = |member: &Member| member.roles().unwrap().homes().unwrap().version();
    let before = version(&map_b);
    map_b.undo_remove_home(removed).await.unwrap();
    assert_eq!(version(&map_b), before);
    a.installation.shutdown().await.unwrap();
    b.installation.shutdown().await.unwrap();
}

// D23 of #745.
#[tokio::test]
async fn undoing_a_removed_signed_home_is_refused_once_the_member_may_not_edit_homes() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, b) = gated_map(&network, &dirs).await;
    let map_b = join(&b, &map_a, &[BEE]).await;
    converge(&[&map_a, &map_b]).await;
    make_managers(&map_a, &[&map_b]).await;
    map_a.add_home(HOME, Timestamp(1)).await.unwrap();
    map_a.add_home(SECOND, Timestamp(1)).await.unwrap();
    wait_for_homes(&[&map_b], &[HOME, SECOND]).await;
    let removed = map_b.remove_home(HOME).await.unwrap().unwrap().unwrap();
    wait_for_homes(&[&map_a], &[SECOND]).await;
    make_managers(&map_a, &[]).await;
    eventually("B to stop being a manager", || async {
        !map_b.may_edit_homes()
    })
    .await;

    assert!(is_not_permitted(map_b.undo_remove_home(removed).await));

    assert_eq!(homes(&map_b).await, [SECOND]);
    a.installation.shutdown().await.unwrap();
    b.installation.shutdown().await.unwrap();
}

// As for unsigned homes in `remove_home_undo`, another map stands in for the
// new epoch.
#[tokio::test]
async fn undoing_a_removed_signed_home_is_refused_in_another_epoch() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, b) = gated_map(&network, &dirs).await;
    map_a.add_home(HOME, Timestamp(1)).await.unwrap();
    map_a.add_home(SECOND, Timestamp(1)).await.unwrap();
    let removed = map_a.remove_home(HOME).await.unwrap().unwrap().unwrap();
    let create = (a.installation).create_gated_map_for(name("Chain"), policy(), &[ARR]);
    let rebased = create.await.unwrap();
    rebased.add_home(SECOND, Timestamp(1)).await.unwrap();
    rebased.pin_system(HOME, Timestamp(1)).await.unwrap();

    let refused = rebased.undo_remove_home(removed).await;

    assert!(matches!(
        refused,
        Err(MemberError::Edit(EditError::OtherEpoch))
    ));
    assert_eq!(homes(&rebased).await, [SECOND]);
    a.installation.shutdown().await.unwrap();
    b.installation.shutdown().await.unwrap();
}

#[tokio::test]
async fn any_other_member_is_refused_and_nothing_is_written() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, b) = gated_map(&network, &dirs).await;
    map_a.add_home(HOME, Timestamp(1)).await.unwrap();
    let map_b = join(&b, &map_a, &[BEE]).await;
    converge(&[&map_a, &map_b]).await;
    wait_for_homes(&[&map_b], &[HOME]).await;
    assert!(map_a.may_edit_homes());
    assert!(!map_b.may_edit_homes());

    let before = (
        map_b.state().await.unwrap(),
        map_b.role_snapshots().unwrap(),
    );
    assert!(is_not_permitted(map_b.add_home(SECOND, Timestamp(2)).await));
    assert!(is_not_permitted(map_b.remove_home(HOME).await));
    assert!(is_not_permitted(
        map_b.set_homes(polarized_core::Homes::new(SECOND)).await
    ));
    let after = (
        map_b.state().await.unwrap(),
        map_b.role_snapshots().unwrap(),
    );
    assert!(before == after, "SECOND isn't even added to the map");
    assert_eq!(map_b.document_homes().await.unwrap(), [HOME]);
    a.installation.shutdown().await.unwrap();
    b.installation.shutdown().await.unwrap();
}

#[tokio::test]
async fn homes_written_straight_into_the_document_change_nothing_for_updated_members() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, b) = gated_map(&network, &dirs).await;
    map_a.add_home(HOME, Timestamp(1)).await.unwrap();
    map_a
        .connect(HOME, SECOND, Timestamp(1), &NoGates)
        .await
        .unwrap();
    let last = map_a
        .connect(SECOND, THIRD, Timestamp(1), &NoGates)
        .await
        .unwrap();
    let map_b = join(&b, &map_a, &[BEE]).await;
    converge(&[&map_a, &map_b]).await;
    wait_for_homes(&[&map_b], &[HOME]).await;

    map_b
        .set_document_homes(polarized_core::Homes::new(THIRD))
        .await
        .unwrap();
    eventually("the write to reach A", || async {
        map_a.document_homes().await.unwrap() == [THIRD]
    })
    .await;
    assert_eq!(homes(&map_a).await, [HOME]);
    assert_eq!(homes(&map_b).await, [HOME]);

    // Nothing fights the old client.
    map_a
        .remove_connection(last, Timestamp(2))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(map_a.document_homes().await.unwrap(), [THIRD]);

    // The next signed change writes the whole list over it.
    map_a.add_home(SECOND, Timestamp(3)).await.unwrap();
    assert_eq!(map_a.document_homes().await.unwrap(), [HOME, SECOND]);
    a.installation.shutdown().await.unwrap();
    b.installation.shutdown().await.unwrap();
}

#[tokio::test]
async fn a_map_holds_at_most_100_homes() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, _b) = gated_map(&network, &dirs).await;
    let hundred: Vec<_> = (0..100).map(|i| SystemId(31000100 + i)).collect();
    map_a
        .set_homes(polarized_core::Homes::try_from(hundred.clone()).unwrap())
        .await
        .unwrap();
    assert!(matches!(
        map_a.add_home(HOME, Timestamp(1)).await,
        Err(MemberError::Homes(HomesRefused::TooMany))
    ));
    assert_eq!(homes(&map_a).await, hundred);
    a.installation.shutdown().await.unwrap();
}

#[tokio::test]
async fn signed_homes_survive_a_restart() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, _b) = gated_map(&network, &dirs).await;
    map_a.add_home(SECOND, Timestamp(1)).await.unwrap();
    map_a.add_home(HOME, Timestamp(1)).await.unwrap();
    let id = map_a.map_id();
    map_a
        .set_document_homes(polarized_core::Homes::new(THIRD))
        .await
        .unwrap();
    a.installation.shutdown().await.unwrap();

    let a = Node::open(&network, &dirs, "a").await;
    let map_a = a.installation.member(id).unwrap();
    assert_eq!(homes(&map_a).await, [SECOND, HOME]);
    a.installation.shutdown().await.unwrap();
}

#[tokio::test]
async fn a_home_edit_that_loses_the_tie_break_is_made_again_on_top_of_the_winner() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, _b) = gated_map(&network, &dirs).await;
    map_a.add_home(HOME, Timestamp(1)).await.unwrap();
    let manager = outside_manager(&map_a, true).await;
    let base = map_a.roles().unwrap();
    map_a.add_home(SECOND, Timestamp(1)).await.unwrap();

    // The manager added THIRD to the same list while A added SECOND.
    let theirs = base.sign_homes(&manager, vec![HOME, THIRD]).unwrap();
    let mut held = map_a.role_snapshots().unwrap();
    assert_eq!(theirs.version(), held.roles().homes().unwrap().version());
    held.insert(polarized_core::Snapshot::Homes(theirs));
    assert!(map_a.insert_snapshots(&held).await.unwrap());

    assert_eq!(homes(&map_a).await, [HOME, THIRD, SECOND]);
    assert_eq!(homes_signer(&map_a), map_a.own_signing_key());
    assert_eq!(map_a.document_homes().await.unwrap(), [HOME, THIRD, SECOND]);

    // A later list that takes SECOND off again is a deliberate edit.
    let later = map_a
        .roles()
        .unwrap()
        .sign_homes(&manager, vec![HOME])
        .unwrap();
    let mut held = map_a.role_snapshots().unwrap();
    held.insert(polarized_core::Snapshot::Homes(later));
    map_a.insert_snapshots(&held).await.unwrap();
    assert_eq!(homes(&map_a).await, [HOME]);
    a.installation.shutdown().await.unwrap();
}

/// The systems with a map-wide entry in `member`'s map.
async fn map_wide(member: &Member) -> Vec<SystemId> {
    let destinations = member.state().await.unwrap().map_destinations;
    destinations.into_keys().collect()
}

// D6 of #614.
#[tokio::test]
async fn an_edit_to_signed_homes_deletes_the_map_wide_entries_of_those_it_adds_or_removes() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, _b) = gated_map(&network, &dirs).await;
    let list = async |systems: &[SystemId]| {
        let written = map_a.write_map_destinations(systems.to_vec(), Timestamp(1));
        written.await.unwrap();
    };
    list(&[HOME, SECOND, THIRD]).await;
    map_a.add_home(HOME, Timestamp(1)).await.unwrap();
    assert_eq!(map_wide(&map_a).await, [SECOND, THIRD]);

    // No edit to the homes: HOME is one already and the only one, and
    // SECOND isn't one.
    list(&[HOME]).await;
    map_a.add_home(HOME, Timestamp(1)).await.unwrap();
    assert!(map_a.remove_home(HOME).await.unwrap().is_err());
    assert!(map_a.remove_home(SECOND).await.unwrap().is_ok());
    assert_eq!(map_wide(&map_a).await, [HOME, SECOND, THIRD]);

    let homes = polarized_core::Homes::try_from(vec![HOME, SECOND]).unwrap();
    map_a.set_homes(homes).await.unwrap();
    assert_eq!(map_wide(&map_a).await, [HOME, THIRD]);
    assert!(map_a.remove_home(HOME).await.unwrap().is_ok());
    assert_eq!(map_wide(&map_a).await, [THIRD]);
    a.installation.shutdown().await.unwrap();
}

#[tokio::test]
async fn an_edit_to_the_homes_made_again_deletes_the_map_wide_entry_again() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, _b) = gated_map(&network, &dirs).await;
    map_a.add_home(HOME, Timestamp(1)).await.unwrap();
    let manager = outside_manager(&map_a, true).await;
    let base = map_a.roles().unwrap();
    map_a.add_home(SECOND, Timestamp(1)).await.unwrap();
    // Written at once by another member, as THIRD's was.
    let written = map_a.write_map_destinations(vec![SECOND, THIRD], Timestamp(1));
    written.await.unwrap();

    let theirs = base.sign_homes(&manager, vec![HOME, THIRD]).unwrap();
    let mut held = map_a.role_snapshots().unwrap();
    held.insert(polarized_core::Snapshot::Homes(theirs));
    assert!(map_a.insert_snapshots(&held).await.unwrap());

    assert_eq!(homes(&map_a).await, [HOME, THIRD, SECOND]);
    // THIRD is the manager's edit, and its app's to clear.
    assert_eq!(map_wide(&map_a).await, [THIRD]);
    a.installation.shutdown().await.unwrap();
}

// D2 of #614.
#[tokio::test]
async fn a_role_lost_while_a_map_wide_edit_waits_its_turn_refuses_it() {
    use polarized_core::{ManagersList, SigningKey, Snapshot};
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    // A manager of a map whose owner's key is ours to sign with.
    let owner = SigningKey::from_bytes([8; 32]);
    let map_id = unsigned_homes_map(&dirs, "a", vec![HOME], Some(&owner));
    let a = Node::open(&network, &dirs, "a").await;
    let map_a = a.installation.member(map_id).unwrap();
    map_a
        .add_map_destination(SECOND, Timestamp(1))
        .await
        .unwrap();
    let mut without_us = map_a.role_snapshots().unwrap();
    let nobody = ManagersList::sign(&owner, 2, vec![]).unwrap();
    without_us.insert(Snapshot::Managers(nobody));

    // The edits are sent first, and `biased` has the role go before any other
    // task runs, such as the one that makes them.
    let (added, removed, lost) = tokio::join!(
        biased;
        map_a.add_map_destination(THIRD, Timestamp(1)),
        map_a.remove_map_destination(SECOND),
        map_a.insert_snapshots(&without_us),
    );

    assert!(lost.unwrap());
    let refused = MapDestinationsRefused::NotPermitted;
    let added = added.unwrap_err();
    assert!(matches!(added, MemberError::MapDestinations(e) if e == refused));
    let removed = removed.unwrap_err();
    assert!(matches!(removed, MemberError::MapDestinations(e) if e == refused));
    assert_eq!(map_wide(&map_a).await, [SECOND]);
    a.installation.shutdown().await.unwrap();
}

#[tokio::test]
async fn two_members_adding_a_home_at_once_both_end_up_in_the_list() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, b) = gated_map(&network, &dirs).await;
    map_a.add_home(HOME, Timestamp(1)).await.unwrap();
    let map_b = join(&b, &map_a, &[BEE]).await;
    converge(&[&map_a, &map_b]).await;
    make_managers(&map_a, &[&map_b]).await;
    wait_for_homes(&[&map_b], &[HOME]).await;

    let (by_a, by_b) = tokio::join!(
        map_a.add_home(SECOND, Timestamp(2)),
        map_b.add_home(THIRD, Timestamp(2)),
    );
    by_a.unwrap();
    by_b.unwrap();

    eventually("both homes to be in both members' lists", || async {
        let (x, y) = (homes(&map_a).await, homes(&map_b).await);
        x == y && x.len() == 3 && x.contains(&SECOND) && x.contains(&THIRD)
    })
    .await;
    a.installation.shutdown().await.unwrap();
    b.installation.shutdown().await.unwrap();
}

#[tokio::test]
async fn a_handover_leaves_the_homes_unchanged_even_before_the_new_owner_signs() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, b) = gated_map(&network, &dirs).await;
    let map_b = join(&b, &map_a, &[BEE]).await;
    let c = Node::open(&network, &dirs, "c").await;
    let map_c = join(&c, &map_a, &[CEE]).await;
    converge(&[&map_a, &map_b, &map_c]).await;
    make_managers(&map_a, &[&map_b]).await;
    // B, the heir, has a list from its time as a manager.
    map_b.add_home(THIRD, Timestamp(1)).await.unwrap();
    wait_for_homes(&[&map_a, &map_c], &[THIRD]).await;
    map_a.add_home(HOME, Timestamp(1)).await.unwrap();
    assert!(map_a.remove_home(THIRD).await.unwrap().is_ok());
    wait_for_homes(&[&map_b, &map_c], &[HOME]).await;
    let heir = map_b.own_signing_key().unwrap();
    let esi_b = b.esi.clone();
    b.installation.shutdown().await.unwrap();

    map_a.hand_over(heir).await.unwrap();
    eventually("C to see B own the map", || async {
        map_c.roles().unwrap().owner() == Some(heir)
    })
    .await;
    assert_eq!(homes(&map_a).await, [HOME]);
    assert_eq!(homes(&map_c).await, [HOME]);
    assert!(is_not_permitted(map_a.add_home(SECOND, Timestamp(2)).await));

    // Back online, the new owner's app signs the same homes itself.
    let b = Node::open_with(&network, &dirs, "b", esi_b).await;
    let map_b = b.installation.member(map_a.map_id()).unwrap();
    eventually("the new owner's own list to be in force", || async {
        [&map_a, &map_b, &map_c]
            .iter()
            .all(|m| homes_signer(m) == Some(heir))
    })
    .await;
    wait_for_homes(&[&map_a, &map_b, &map_c], &[HOME]).await;
    map_b.add_home(SECOND, Timestamp(3)).await.unwrap();
    wait_for_homes(&[&map_a, &map_b, &map_c], &[HOME, SECOND]).await;
    for node in [a, b, c] {
        node.installation.shutdown().await.unwrap();
    }
}

#[tokio::test]
async fn removing_the_manager_who_signed_the_homes_leaves_them_unchanged() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, b) = gated_map(&network, &dirs).await;
    map_a.add_home(HOME, Timestamp(1)).await.unwrap();
    let map_b = join(&b, &map_a, &[BEE]).await;
    converge(&[&map_a, &map_b]).await;
    make_managers(&map_a, &[&map_b]).await;
    map_b.add_home(SECOND, Timestamp(2)).await.unwrap();
    wait_for_homes(&[&map_a], &[HOME, SECOND]).await;
    assert_eq!(homes_signer(&map_a), map_b.own_signing_key());

    map_a.sign_managers(vec![]).await.unwrap();

    assert_eq!(homes(&map_a).await, [HOME, SECOND]);
    assert_eq!(homes_signer(&map_a), map_a.own_signing_key());
    eventually("B to stop being a manager", || async {
        !map_b.may_edit_homes()
    })
    .await;
    assert_eq!(homes(&map_b).await, [HOME, SECOND]);
    assert!(is_not_permitted(map_b.remove_home(HOME).await));
    a.installation.shutdown().await.unwrap();
    b.installation.shutdown().await.unwrap();
}

#[tokio::test]
async fn while_ownership_is_forked_the_managers_and_the_fork_point_key_edit_homes() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, b) = gated_map(&network, &dirs).await;
    let map_b = join(&b, &map_a, &[BEE]).await;
    let c = Node::open(&network, &dirs, "c").await;
    let map_c = join(&c, &map_a, &[CEE]).await;
    converge(&[&map_a, &map_b, &map_c]).await;
    map_a.add_home(HOME, Timestamp(1)).await.unwrap();
    make_managers(&map_a, &[&map_b]).await;
    map_a
        .fork_ownership(map_b.own_signing_key().unwrap())
        .await
        .unwrap();
    wait_for_fork(&[&map_b, &map_c]).await;

    wait_for_homes(&[&map_a, &map_b, &map_c], &[HOME]).await;
    map_b.add_home(SECOND, Timestamp(2)).await.unwrap();
    wait_for_homes(&[&map_a, &map_b, &map_c], &[HOME, SECOND]).await;
    map_a.add_home(THIRD, Timestamp(3)).await.unwrap();
    wait_for_homes(&[&map_a, &map_b, &map_c], &[HOME, SECOND, THIRD]).await;
    assert!(is_not_permitted(map_c.remove_home(HOME).await));
    for node in [a, b, c] {
        node.installation.shutdown().await.unwrap();
    }
}

/// Writes, in installation `node`, a gated map with an owner key from before
/// signed homes, whose document has `homes`. The installation owns it, or
/// with `founder`, is the one manager that key named.
fn unsigned_homes_map(
    dirs: &Dirs,
    node: &str,
    homes: Vec<SystemId>,
    founder: Option<&polarized_core::SigningKey>,
) -> polarized_core::MapId {
    use polarized_core::{ActorId, Homes, MapDocument, MapId};
    use polarized_store::{DataDir, MapRecord, MapSecret, RolesRecord, SigningSecret};

    let map_id = MapId([43; 16]);
    let dir = DataDir::open(dirs.path(node)).unwrap();
    let actor = ActorId(vec![1; 16]);
    let mut doc = MapDocument::create(map_id, name("Old"), actor.clone());
    doc.set_homes(&Homes::try_from(homes).unwrap()).unwrap();
    let key = polarized_core::SigningKey::from_bytes([7; 32]);
    let managers = founder.map(|founder| {
        let list = polarized_core::ManagersList::sign(founder, 1, vec![key.public()]).unwrap();
        polarized_core::Snapshot::Managers(list).to_bytes()
    });
    let record = MapRecord {
        map_id,
        epoch: Some(doc.id().epoch),
        onion_nickname: "pz-unsigned-homes".to_owned(),
        actor_id: actor,
        secret: MapSecret([5; 32]),
        switches: [(ARR, true)].into(),
        switch_default: false,
        known_peers: Vec::new(),
        policy: Some(policy()),
        gate_drops: Default::default(),
        roles: Some(RolesRecord {
            founding_owner: founder.unwrap_or(&key).public().to_bytes(),
            signing_key: SigningSecret(key.to_bytes()),
            snapshots: managers.into_iter().collect(),
        }),
        presence_shown: Default::default(),
        heard_of: Default::default(),
        known_seen: Default::default(),
    };
    dir.create_map(&record, &doc.save()).unwrap();
    map_id
}

#[tokio::test]
async fn a_map_from_before_signed_homes_gets_them_signed_the_same_and_in_order() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let map_id = unsigned_homes_map(&dirs, "a", vec![THIRD, HOME, SECOND], None);
    let a = Node::open(&network, &dirs, "a").await;
    let map_a = a.installation.member(map_id).unwrap();
    eventually("the owner's app to sign the homes", || async {
        homes_signer(&map_a).is_some()
    })
    .await;
    assert_eq!(homes(&map_a).await, [THIRD, HOME, SECOND]);
    assert_eq!(map_a.roles().unwrap().homes().unwrap().version(), 1);
    a.installation.shutdown().await.unwrap();
}

#[tokio::test]
async fn a_map_with_more_than_100_unsigned_homes_gets_its_first_100_signed() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let many: Vec<_> = (0..130).map(|i| SystemId(31000100 + i)).collect();
    let map_id = unsigned_homes_map(&dirs, "a", many.clone(), None);
    let a = Node::open(&network, &dirs, "a").await;
    let map_a = a.installation.member(map_id).unwrap();
    wait_for_homes(&[&map_a], &many[..100]).await;
    assert!(homes_signer(&map_a).is_some());
    a.installation.shutdown().await.unwrap();
}

#[tokio::test]
async fn in_a_gated_map_without_an_owner_key_any_member_edits_the_homes() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a) = old_gated_map(&network, &dirs).await;
    let b = Node::open(&network, &dirs, "b").await;
    let map_b = join(&b, &map_a, &[BEE]).await;
    converge(&[&map_a, &map_b]).await;
    assert!(map_a.may_edit_homes() && map_b.may_edit_homes());
    map_b.add_home(HOME, Timestamp(1)).await.unwrap();
    map_b.add_home(SECOND, Timestamp(1)).await.unwrap();
    wait_for_homes(&[&map_a], &[HOME, SECOND]).await;
    assert!(map_a.remove_home(HOME).await.unwrap().is_ok());
    wait_for_homes(&[&map_a, &map_b], &[SECOND]).await;
    assert!(map_a.role_snapshots().is_none());
    a.installation.shutdown().await.unwrap();
    b.installation.shutdown().await.unwrap();
}

#[tokio::test]
async fn a_managers_app_signs_the_unsigned_homes_too() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let founder = polarized_core::SigningKey::from_bytes([8; 32]);
    let map_id = unsigned_homes_map(&dirs, "a", vec![SECOND, HOME], Some(&founder));
    let a = Node::open(&network, &dirs, "a").await;
    let map_a = a.installation.member(map_id).unwrap();
    eventually("the manager's app to sign the homes", || async {
        homes_signer(&map_a) == map_a.own_signing_key()
    })
    .await;
    assert_eq!(homes(&map_a).await, [SECOND, HOME]);
    a.installation.shutdown().await.unwrap();
}

#[tokio::test]
async fn a_new_owner_that_gets_the_handover_without_its_homes_keeps_the_ones_it_had() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let founder = polarized_core::SigningKey::from_bytes([8; 32]);
    let map_id = unsigned_homes_map(&dirs, "a", vec![THIRD], Some(&founder));
    let a = Node::open(&network, &dirs, "a").await;
    let map_a = a.installation.member(map_id).unwrap();
    eventually("the homes to be signed", || async {
        homes_signer(&map_a).is_some()
    })
    .await;
    let me = map_a.own_signing_key().unwrap();
    let insert = async |snapshot| {
        let mut held = map_a.role_snapshots().unwrap();
        held.insert(snapshot);
        map_a.insert_snapshots(&held).await.unwrap()
    };
    let by_founder = map_a
        .roles()
        .unwrap()
        .sign_homes(&founder, vec![HOME, SECOND])
        .unwrap();
    assert!(insert(polarized_core::Snapshot::Homes(by_founder)).await);
    assert_eq!(homes(&map_a).await, [HOME, SECOND]);

    // An old client passes on the link alone. A's own list, THIRD, is from
    // its time as a manager, and so is the document's.
    let managers = polarized_core::ManagersList::sign(&founder, 1, vec![me]).unwrap();
    let link = polarized_core::Handover::sign(&founder, 1, me, managers, None).unwrap();
    // As received: what the sender holds, without the homes.
    let theirs = polarized_core::RoleSnapshots::from_entries(
        map_id,
        founder.public(),
        [polarized_core::Snapshot::Handover(link)
            .to_bytes()
            .as_slice()],
    );
    assert!(map_a.insert_snapshots(&theirs).await.unwrap());
    assert_eq!(map_a.roles().unwrap().owner(), Some(me));
    assert_eq!(homes(&map_a).await, [HOME, SECOND]);
    assert_eq!(homes_signer(&map_a), Some(me));
    a.installation.shutdown().await.unwrap();
}

#[tokio::test]
async fn an_inflated_version_blocks_home_edits_only_until_its_manager_is_removed() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, _b) = gated_map(&network, &dirs).await;
    map_a.add_home(HOME, Timestamp(1)).await.unwrap();
    let manager = outside_manager(&map_a, true).await;
    let inflated =
        polarized_core::HomeList::sign(&manager, u64::MAX, 0, vec![HOME, SECOND, THIRD]).unwrap();
    let mut held = map_a.role_snapshots().unwrap();
    held.insert(polarized_core::Snapshot::Homes(inflated));
    map_a.insert_snapshots(&held).await.unwrap();
    assert!(matches!(
        map_a.remove_home(SECOND).await,
        Err(MemberError::Homes(HomesRefused::NoLaterVersion))
    ));

    map_a.sign_managers(vec![]).await.unwrap();
    assert_eq!(homes(&map_a).await, [HOME, SECOND, THIRD]);
    assert_eq!(map_a.roles().unwrap().homes().unwrap().version(), 3);
    assert!(map_a.remove_home(SECOND).await.unwrap().is_ok());
    assert_eq!(homes(&map_a).await, [HOME, THIRD]);
    a.installation.shutdown().await.unwrap();
}

// --- Only the owner and the managers rename the map (ADR 0018, #511) ---

/// Waits until every member's map is called `expected`.
async fn wait_for_name(members: &[&Member], expected: &str) {
    eventually(&format!("the map to be called {expected}"), || async {
        for member in members {
            if member.state().await.unwrap().meta.name != name(expected) {
                return false;
            }
        }
        true
    })
    .await;
}

/// Renames the map as `member`, which must be refused and write nothing.
async fn assert_cannot_rename(member: &Member) {
    assert!(!member.may_rename());
    let before = member.state().await.unwrap();
    let mut status = member.status();
    let refused = member.rename(name("Not theirs to name")).await;
    assert!(matches!(refused, Err(MemberError::RenameNotPermitted)));
    assert!(member.state().await.unwrap() == before);
    while let Ok(status) = status.try_recv() {
        assert!(!matches!(status, Status::Changed { .. }), "{status:?}");
    }
}

#[tokio::test]
async fn the_owner_and_a_manager_rename_the_map_and_any_other_member_is_refused() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, b) = gated_map(&network, &dirs).await;
    let map_b = join(&b, &map_a, &[BEE]).await;
    converge(&[&map_a, &map_b]).await;
    assert!(map_a.may_rename());
    map_a.rename(name("By the owner")).await.unwrap();
    wait_for_name(&[&map_a, &map_b], "By the owner").await;
    converge(&[&map_a, &map_b]).await;
    assert_cannot_rename(&map_b).await;

    make_managers(&map_a, &[&map_b]).await;
    assert!(map_b.may_rename());
    map_b.rename(name("By a manager")).await.unwrap();
    wait_for_name(&[&map_a, &map_b], "By a manager").await;
    converge(&[&map_a, &map_b]).await;

    map_a.sign_managers(vec![]).await.unwrap();
    eventually("B to stop being a manager", || async {
        !map_b.may_rename()
    })
    .await;
    assert_cannot_rename(&map_b).await;
    wait_for_name(&[&map_a, &map_b], "By a manager").await;
    a.installation.shutdown().await.unwrap();
    b.installation.shutdown().await.unwrap();
}

#[tokio::test]
async fn while_ownership_is_forked_the_managers_and_the_fork_point_key_rename_the_map() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, b) = gated_map(&network, &dirs).await;
    let map_b = join(&b, &map_a, &[BEE]).await;
    let c = Node::open(&network, &dirs, "c").await;
    let map_c = join(&c, &map_a, &[CEE]).await;
    converge(&[&map_a, &map_b, &map_c]).await;
    make_managers(&map_a, &[&map_b]).await;
    map_a
        .fork_ownership(map_b.own_signing_key().unwrap())
        .await
        .unwrap();
    wait_for_fork(&[&map_a, &map_b, &map_c]).await;

    map_b.rename(name("By a manager")).await.unwrap();
    wait_for_name(&[&map_a, &map_b, &map_c], "By a manager").await;
    map_a.rename(name("By the fork point")).await.unwrap();
    wait_for_name(&[&map_a, &map_b, &map_c], "By the fork point").await;
    converge(&[&map_a, &map_b, &map_c]).await;
    assert_cannot_rename(&map_c).await;
    for node in [a, b, c] {
        node.installation.shutdown().await.unwrap();
    }
}

#[tokio::test]
async fn a_name_an_old_client_writes_without_a_role_still_syncs() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, b) = gated_map(&network, &dirs).await;
    let map_b = join(&b, &map_a, &[BEE]).await;
    converge(&[&map_a, &map_b]).await;
    assert!(!map_b.may_rename());

    map_b.rename_document(name("By anyone")).await.unwrap();
    wait_for_name(&[&map_a, &map_b], "By anyone").await;

    // The owner can put it right.
    map_a.rename(name("By the owner")).await.unwrap();
    wait_for_name(&[&map_a, &map_b], "By the owner").await;
    a.installation.shutdown().await.unwrap();
    b.installation.shutdown().await.unwrap();
}

#[tokio::test]
async fn in_a_gated_map_without_an_owner_key_any_member_renames_it() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a) = old_gated_map(&network, &dirs).await;
    let b = Node::open(&network, &dirs, "b").await;
    let map_b = join(&b, &map_a, &[BEE]).await;
    converge(&[&map_a, &map_b]).await;
    assert!(map_a.may_rename() && map_b.may_rename());
    map_b.rename(name("By any member")).await.unwrap();
    wait_for_name(&[&map_a, &map_b], "By any member").await;
    a.installation.shutdown().await.unwrap();
    b.installation.shutdown().await.unwrap();
}

// Kills (ADR 0019)

/// `node` reads kill `id` from zKillboard's feed, at once: it has a map
/// with no peers. That is also the kill's number, so a later one must be
/// higher; those below it have kills from long ago.
async fn reads_a_kill(node: &Node, id: u64) {
    node.installation.create_map(name("Alone")).await.unwrap();
    let now = SystemTime::now();
    let feed = ScriptedFeed::default();
    for number in 1..=id {
        let ago = match number == id {
            true => Duration::ZERO,
            false => Duration::from_secs(4 * 3600),
        };
        feed.publish(kill_at(number, now - ago), now);
    }
    let turns = FeedTurns::new(feed.clone());
    feed.read_all(&turns, &node.installation, now).await;
}

/// The IDs of the kills `member`'s map holds.
fn kills(member: &Member) -> BTreeSet<u64> {
    member.kills().borrow().iter().map(|k| k.id.0).collect()
}

#[tokio::test(start_paused = true)]
async fn a_peers_kills_stay_once_it_is_dropped_and_no_more_are_taken_from_it() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let hourly = RecheckTiming::default();
    let (a, map_a, b, map_b) = b_dialed_by_a(&network, &dirs, hourly, Duration::ZERO).await;
    reads_a_kill(&b, 1).await;
    eventually("B's kill", || async { kills(&map_a) == [1].into() }).await;

    // A drops B, but the `GateDrop` doesn't get out, so the session lives on.
    a.transport.stall_writes();
    map_a.sign_acl(true, vec![ARR]).await.unwrap();
    let addr_b = address(&map_b).await;
    wait_for_peer(&map_a, &addr_b, Kind::Refused).await;
    reads_a_kill(&b, 2).await;
    tokio::time::sleep(Duration::from_secs(5)).await;

    assert_eq!(kills(&map_a), [1].into());
    a.installation.shutdown().await.unwrap();
    b.installation.shutdown().await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn with_no_character_on_no_kills_are_taken_and_the_next_session_brings_them() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let hourly = RecheckTiming::default();
    let (a, map_a, b, map_b) = b_dialed_by_a(&network, &dirs, hourly, Duration::ZERO).await;
    let addr_b = address(&map_b).await;
    reads_a_kill(&b, 1).await;
    eventually("B's kill", || async { kills(&map_a) == [1].into() }).await;

    // A's goodbye doesn't get out, so the session lives on.
    a.transport.stall_writes();
    map_a.set_switch(ARR, false).await.unwrap();
    reads_a_kill(&b, 2).await;
    tokio::time::sleep(Duration::from_secs(5)).await;
    assert!(common::peer_is(&map_a, &addr_b, Kind::Connected));
    assert_eq!(kills(&map_a), [1].into());

    // On again, A would never be sent kill 2 in this session. B can dial A.
    b.transport.set_blocked(false);
    map_a.set_switch(ARR, true).await.unwrap();
    reads_a_kill(&b, 3).await;
    tokio::time::sleep(REDIAL_INTERVAL * 2).await;
    assert_eq!(kills(&map_a), [1, 2, 3].into());
    a.installation.shutdown().await.unwrap();
    b.installation.shutdown().await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn fetching_snapshots_passes_no_kills_on_either_way() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, b, map_b) = taken_off_the_acl(&network, &dirs).await;
    reads_a_kill(&a, 1).await;
    // B takes none while no character of its own is on.
    reads_a_kill(&b, 2).await;

    // B only fetches from A, and learns that it is let back in.
    map_a.sign_acl(true, vec![ARR, BEE]).await.unwrap();
    tokio::time::sleep(ROLES_FETCH_INTERVAL + REDIAL_INTERVAL).await;
    assert!(map_b.admits(BEE), "B fetched");
    assert_eq!((kills(&map_a), kills(&map_b)), ([1].into(), [].into()));

    // Once both pass the gate, they share them.
    map_b.set_switch(BEE, true).await.unwrap();
    eventually("both kills on both", || async {
        [&map_a, &map_b]
            .iter()
            .all(|map| kills(map) == [1, 2].into())
    })
    .await;
    a.installation.shutdown().await.unwrap();
    b.installation.shutdown().await.unwrap();
}

// --- The online list in gated maps (ADR 0022) ---

/// A peer that shows a token for `character`, and has reported it online.
async fn peer_with(
    network: &MemoryNetwork,
    (a, map_a): (&Node, &Member),
    nickname: &str,
    character: u64,
) -> FakePeer {
    let tokens = vec![token(&a.esi, character, TOKEN_LIFETIME)];
    let mut peer = FakePeer::connect_with(network, map_a, nickname, tokens).await;
    peer.send_presence(vec![online(character)]).await;
    wait_for_peer(map_a, &peer.addr, Kind::Connected).await;
    peer
}

/// What `entries` say of the member at `addr`.
fn says_of(entries: &[OnlineEntry], addr: &polarized_runtime::OnionAddr) -> Option<Presence> {
    let entry = entries.iter().find(|e| e.member == addr.public_key())?;
    Some(entry.snapshot.presence.clone())
}

#[tokio::test(start_paused = true)]
async fn characters_that_were_passed_on_are_shown_only_while_the_acl_lists_them() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, _b) = gated_map(&network, &dirs).await;
    map_a.sign_acl(true, vec![ARR, BEE]).await.unwrap();
    let mut peer = peer_with(&network, (&a, &map_a), "peer", BEE).await;
    let far = MemoryNetwork::address_of("far");
    let entry = listed(
        &far,
        (1, 1),
        Presence::Online(vec![online(CEE), online(ARR)]),
    );
    peer.send_online(vec![entry]).await;
    wait_until_shown(&map_a, &[ARR, BEE]).await;
    assert_eq!(shown_from(&map_a, ARR), Some(far));

    map_a.sign_acl(true, vec![ARR, BEE, CEE]).await.unwrap();
    wait_until_shown(&map_a, &[ARR, BEE, CEE]).await;
    a.installation.shutdown().await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn only_a_connected_peers_passing_characters_are_passed_on() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, _b) = gated_map(&network, &dirs).await;
    let mut one = peer_with(&network, (&a, &map_a), "one", BEE).await;
    one.send_presence(vec![online(BEE), online(CEE)]).await;
    settle().await;
    let mut two = peer_with(&network, (&a, &map_a), "two", CEE).await;
    let list = two.next_online().await.unwrap();
    let bee = Presence::Online(vec![online(BEE)]);
    assert_eq!(says_of(&list, &one.addr), Some(bee));
    a.installation.shutdown().await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn a_dropped_peer_is_neither_shown_nor_listed_whoever_lists_it() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, _b) = gated_map(&network, &dirs).await;
    let mut dropped = peer_with(&network, (&a, &map_a), "dropped", BEE).await;
    let mut other = peer_with(&network, (&a, &map_a), "other", CEE).await;
    wait_until_shown(&map_a, &[BEE, CEE]).await;
    map_a.sign_acl(true, vec![ARR, CEE]).await.unwrap();
    assert_eq!(
        hears_gate_drop(&mut dropped).await,
        Some(GateReason::NotAdmitted)
    );
    wait_until_shown(&map_a, &[CEE]).await;

    // Another lists it, with a character that is on the ACL.
    let own = other.own_entry(Presence::Online(vec![online(CEE)]));
    let entry = listed(&dropped.addr, (9, 9), Presence::Online(vec![online(ARR)]));
    other.send_online(vec![own, entry]).await;
    tokio::time::sleep(REDIAL_INTERVAL * 2).await;
    assert_eq!(shown(&map_a), [CEE]);
    assert_eq!(a.transport.dials(), 0);
    let mut late = peer_with(&network, (&a, &map_a), "late", CEE).await;
    let list = late.next_online().await.unwrap();
    assert!(says_of(&list, &other.addr).is_some());
    assert_eq!(says_of(&list, &dropped.addr), None);

    // Once the ACL may admit it, what others say of it counts again, though
    // the two aren't connected.
    map_a.sign_acl(true, vec![ARR, BEE, CEE]).await.unwrap();
    settle().await;
    let own = other.own_entry(Presence::Online(vec![online(CEE)]));
    let entry = listed(&dropped.addr, (9, 10), Presence::Online(vec![online(BEE)]));
    other.send_online(vec![own, entry]).await;
    wait_until_shown(&map_a, &[BEE, CEE]).await;
    assert_eq!(shown_from(&map_a, BEE), Some(dropped.addr.clone()));

    // Once it passes, it is back.
    let _back = peer_with(&network, (&a, &map_a), "dropped", BEE).await;
    wait_until_shown(&map_a, &[BEE, CEE]).await;
    a.installation.shutdown().await.unwrap();
}

/// Two members of the map of `invite` that its creator has never heard of,
/// nor they of it: "allowed" with CEE, and "outsider" with OUTSIDER.
async fn strangers(
    network: &MemoryNetwork,
    dirs: &Dirs,
    invite: &Invite,
) -> Vec<(Node, Member, polarized_runtime::OnionAddr)> {
    let nobody = vec![MemoryNetwork::address_of("nobody")];
    let lost = Invite::new(
        invite.map_id(),
        invite.secret().clone(),
        name("Chain"),
        nobody,
    )
    .unwrap()
    .with_policy(policy())
    .with_owner_key(invite.owner_key().unwrap());
    let mut nodes = Vec::new();
    for (node, character) in [("allowed", CEE), ("outsider", OUTSIDER)] {
        let node = Node::open(network, dirs, node).await;
        node.esi.believe_outsiders();
        let characters = [character];
        let join = (node.installation).join_switched_on(lost.clone(), &characters);
        let member = join.await.unwrap().member;
        let addr = member.wait_for_onion_service().await.unwrap();
        nodes.push((node, member, addr));
    }
    nodes
}

#[tokio::test(start_paused = true)]
async fn an_address_heard_of_becomes_a_known_peer_only_once_it_passes_the_gate() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, _b) = gated_map(&network, &dirs).await;
    let mut peer = peer_with(&network, (&a, &map_a), "peer", BEE).await;
    let known = map_a.known_peers();

    let invite = map_a.invite().await.unwrap();
    let nodes = strangers(&network, &dirs, &invite).await;
    let own = peer.own_entry(Presence::Online(vec![online(BEE)]));
    let entry = |i: usize| listed(&nodes[i].2, (1, 1), Presence::Online(Vec::new()));
    peer.send_online(vec![own, entry(0), entry(1)]).await;

    let (_, outsider, outsider_addr) = &nodes[1];
    let not_allowed = RefusalReason::OurCharactersRefused(GateReason::NotAllowed);
    let addr_a = invite.addresses()[0].clone();
    wait_for_refusal(outsider, &addr_a, not_allowed).await;
    wait_for_peer(&map_a, &nodes[0].2, Kind::Connected).await;
    converge(&[&map_a, &nodes[0].1]).await;
    settle().await;
    let mut expected = vec![nodes[0].2.clone()];
    expected.extend(known);
    assert_eq!(map_a.known_peers(), expected);
    assert!(!map_a.peers().contains_key(outsider_addr));

    // Nor is it tried again.
    let dials = a.transport.dials();
    tokio::time::sleep(REDIAL_INTERVAL * 2).await;
    assert_eq!(a.transport.dials(), dials);
    a.installation.shutdown().await.unwrap();
    for (node, ..) in nodes {
        node.installation.shutdown().await.unwrap();
    }
}

// --- Addresses on the roster (ADR 0022, #719) ---

/// Restarts `a` with these on its map's roster besides who is on it:
/// characters, each with its member's address.
async fn restart_with_roster(
    network: &MemoryNetwork,
    dirs: &Dirs,
    a: Node,
    roster: &[(&polarized_runtime::OnionAddr, u64)],
) -> (Node, Member) {
    a.installation.shutdown().await.unwrap();
    let entries: Vec<_> = roster.iter().map(|(m, id)| (m.as_str(), *id)).collect();
    common::add_to_roster(&dirs.path("a"), &entries);
    let a = Node::open_with(network, dirs, "a", a.esi.clone()).await;
    let map_a = a.installation.members().pop().unwrap();
    (a, map_a)
}

const MINUTE: Duration = Duration::from_secs(60);

#[tokio::test(start_paused = true)]
async fn an_address_on_the_roster_becomes_a_known_peer_only_once_it_passes_the_gate() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, _b) = gated_map(&network, &dirs).await;
    let acl = vec![ARR, CEE, OUTSIDER];
    map_a.sign_acl(true, acl.clone()).await.unwrap();
    let invite = map_a.invite().await.unwrap();
    let mut nodes = strangers(&network, &dirs, &invite).await;
    let (allowed, outsider) = (nodes[0].2.clone(), nodes[1].2.clone());
    let unlisted = MemoryNetwork::address_of("unlisted");
    let roster = [
        (&allowed, DEE),
        (&allowed, CEE),
        (&outsider, OUTSIDER),
        (&unlisted, BEE),
    ];
    let (a, map_a) = restart_with_roster(&network, &dirs, a, &roster).await;

    let not_allowed = RefusalReason::OurCharactersRefused(GateReason::NotAllowed);
    wait_for_refusal(&nodes[1].1, &invite.addresses()[0], not_allowed).await;
    let refused_at = tokio::time::Instant::now();
    wait_for_peer(&map_a, &allowed, Kind::Connected).await;
    settle().await;
    assert_eq!(map_a.known_peers(), std::slice::from_ref(&allowed));
    assert!(!map_a.peers().contains_key(&outsider));
    assert_eq!(
        a.transport.dials_to(&unlisted),
        0,
        "no character on the ACL"
    );

    // Even without a session, the refused one waits an hour, ten minutes of
    // which the computer sleeps.
    let (node, ..) = nodes.remove(0);
    node.installation.shutdown().await.unwrap();
    wait_for_peer(&map_a, &allowed, Kind::Unreachable).await;
    a.installation.set_clock_ahead(10 * 60 * 1000);
    tokio::time::sleep_until(refused_at + 49 * MINUTE).await;
    assert_eq!(a.transport.dials_to(&outsider), 1);
    tokio::time::sleep_until(refused_at + 52 * MINUTE).await;
    assert_eq!(a.transport.dials_to(&outsider), 2);
    assert!(!map_a.peers().contains_key(&outsider));

    // The ACL says who is a candidate as it is now.
    assert_eq!(a.transport.dials_to(&unlisted), 0);
    let mut with_bee = acl.clone();
    with_bee.push(BEE);
    map_a.sign_acl(true, with_bee).await.unwrap();
    common::eventually("the one now on the ACL to be dialed", || async {
        a.transport.dials_to(&unlisted) == 1
    })
    .await;
    map_a.sign_acl(true, acl).await.unwrap();
    settle().await;
    tokio::time::sleep(HOUR).await;
    assert_eq!(a.transport.dials_to(&unlisted), 1);

    // With no character on, it only fetches snapshots from known peers.
    map_a.set_switch(ARR, false).await.unwrap();
    settle().await;
    let dials = |a: &Node| {
        (
            a.transport.dials_to(&outsider),
            a.transport.dials_to(&allowed),
        )
    };
    let before = dials(&a);
    tokio::time::sleep(3 * HOUR).await;
    assert_eq!(dials(&a).0, before.0);
    assert!(dials(&a).1 > before.1);
    a.installation.shutdown().await.unwrap();
    for (node, ..) in nodes {
        node.installation.shutdown().await.unwrap();
    }
}

#[tokio::test(start_paused = true)]
async fn a_dropped_peer_on_the_roster_is_not_dialed_sooner() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, _, b, map_b) = dropped_pair(&network, &dirs).await;
    let dropped_at = tokio::time::Instant::now();
    let addr_b = address(&map_b).await;
    let (a, map_a) = restart_with_roster(&network, &dirs, a, &[(&addr_b, BEE)]).await;
    assert!(map_a.dropped_peers().contains_key(&addr_b));
    tokio::time::sleep_until(dropped_at + HOUR - MINUTE).await;
    assert_eq!(a.transport.dials_to(&addr_b), 0);
    tokio::time::sleep_until(dropped_at + HOUR + MINUTE).await;
    assert_eq!(a.transport.dials_to(&addr_b), 1);
    a.installation.shutdown().await.unwrap();
    b.installation.shutdown().await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn a_peer_forgotten_for_the_acl_is_dialed_for_the_roster_an_hour_later_or_once_the_acl_changes()
 {
    for acl_changes in [false, true] {
        let network = MemoryNetwork::new();
        let dirs = Dirs::new();
        let (a, map_a, b) = gated_map(&network, &dirs).await;
        let map_b = join(&b, &map_a, &[BEE]).await;
        converge(&[&map_a, &map_b]).await;
        let addr_b = address(&map_b).await;
        // Another of its characters is on the roster and stays on the ACL.
        let (a, map_a) = restart_with_roster(&network, &dirs, a, &[(&addr_b, CEE)]).await;
        wait_for_peer(&map_a, &addr_b, Kind::Connected).await;
        map_a.sign_acl(true, vec![ARR, CEE]).await.unwrap();
        common::eventually("B to be forgotten", || async {
            map_a.known_peers().is_empty()
        })
        .await;
        let forgotten_at = tokio::time::Instant::now();
        let before = a.transport.dials_to(&addr_b);

        // Other signed changes, such as of the homes, don't end the wait.
        tokio::time::sleep_until(forgotten_at + 10 * MINUTE).await;
        map_a.add_home(HOME, Timestamp(1)).await.unwrap();
        tokio::time::sleep_until(forgotten_at + 30 * MINUTE).await;
        assert_eq!(a.transport.dials_to(&addr_b), before);
        if acl_changes {
            map_a.sign_acl(true, vec![ARR, CEE, DEE]).await.unwrap();
        } else {
            tokio::time::sleep_until(forgotten_at + HOUR - MINUTE).await;
            assert_eq!(a.transport.dials_to(&addr_b), before);
            tokio::time::sleep_until(forgotten_at + HOUR).await;
        }
        tokio::time::sleep(MINUTE / 2).await;
        // The second may be the one every half hour or so.
        let dials = a.transport.dials_to(&addr_b) - before;
        assert!((1..=2).contains(&dials), "{dials}");
        assert!(map_a.known_peers().is_empty());
        a.installation.shutdown().await.unwrap();
        b.installation.shutdown().await.unwrap();
    }
}
