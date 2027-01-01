//! Helpers shared by the networked runtime tests.

mod fake_peer;
mod kills;
mod no_gates;
mod scripted_feed;
mod transport;

use std::future::Future;
use std::path::{Path, PathBuf};
use std::time::Duration;

use polarized_core::{DocumentId, MapDocument, MapName, RosterEntry, System, SystemId, Timestamp};
use polarized_runtime::{
    Character, CharacterPresence, GateServices, Installation, Invite, JoinOutcome, Member,
    MemberError, MemoryNetwork, OnionAddr, PeerState, Reported, Status,
};
use polarized_store::{DataDir, MapRecord};
use tokio::sync::broadcast;

pub use fake_peer::{FakePeer, SelfReport, listed};
pub use kills::{ids, kill_at, news, next_kills, now};
pub use no_gates::NoGates;
pub use scripted_feed::ScriptedFeed;
pub use transport::TestTransport;

/// One installation on the test network.
pub struct Node {
    pub installation: Installation,
    pub transport: TestTransport,
}

impl Node {
    pub async fn open(network: &MemoryNetwork, dirs: &Dirs, name: &str) -> Self {
        let transport = TestTransport::new(network);
        let installation = Installation::open(dirs.path(name), transport.clone())
            .await
            .unwrap();
        Self {
            installation,
            transport,
        }
    }

    /// [`open`](Self::open) with `gate` for gated maps.
    pub async fn open_gated(
        network: &MemoryNetwork,
        dirs: &Dirs,
        name: &str,
        gate: impl GateServices + 'static,
    ) -> Self {
        let transport = TestTransport::new(network);
        let installation = Installation::open_with_gate(dirs.path(name), transport.clone(), gate)
            .await
            .unwrap();
        Self {
            installation,
            transport,
        }
    }
}

/// A creates a map with one system; B joins it with A's invite. Returns
/// once both hold the map.
pub async fn shared_map(network: &MemoryNetwork, dirs: &Dirs) -> (Node, Member, Node, Member) {
    let a = Node::open(network, dirs, "a").await;
    let map_a = a.installation.create_map(name("Chain")).await.unwrap();
    add_system(&map_a, 31000001).await;
    let b = Node::open(network, dirs, "b").await;
    let map_b = b
        .installation
        .join(map_a.invite().await.unwrap())
        .await
        .unwrap()
        .member;
    converge(&[&map_a, &map_b]).await;
    (a, map_a, b, map_b)
}

/// This member's own onion address.
pub async fn address(member: &Member) -> polarized_runtime::OnionAddr {
    member.invite().await.unwrap().addresses()[0].clone()
}

/// Waits until `member` sees `peer` in a state of `kind`.
pub async fn wait_for_peer(member: &Member, peer: &polarized_runtime::OnionAddr, kind: Kind) {
    eventually(&format!("{peer} to be {kind:?}"), || async {
        peer_is(member, peer, kind)
    })
    .await;
}

/// How long a test waits for something that should happen promptly. The
/// in-memory network makes it near instant; this only bounds a failure.
pub const PATIENCE: Duration = Duration::from_secs(20);

/// Temporary data directories, removed when dropped.
pub struct Dirs(tempfile::TempDir);

impl Dirs {
    pub fn new() -> Self {
        Self(tempfile::tempdir().unwrap())
    }

    pub fn path(&self, name: &str) -> PathBuf {
        self.0.path().join(name)
    }
}

pub fn name(s: &str) -> MapName {
    MapName::new(s.to_owned()).unwrap()
}

pub async fn add_system(member: &Member, id: u32) {
    member
        .put_system(System::new(SystemId(id), Timestamp(1)))
        .await
        .unwrap();
}

/// The IDs of the systems on the map, in order.
pub async fn systems(member: &Member) -> Vec<u32> {
    member
        .state()
        .await
        .unwrap()
        .systems
        .keys()
        .map(|s| s.0)
        .collect()
}

/// Polls `check` until it is true, failing the test after [`PATIENCE`].
///
/// Under paused time each sleep lets the clock jump, but not while the disk
/// is written to. So there both have to run out: simulated time, as a slow
/// disk takes only real time (#519), and real time, as reconnecting can take
/// minutes of simulated time.
pub async fn eventually<F, Fut>(what: &str, check: F)
where
    F: FnMut() -> Fut,
    Fut: Future<Output = bool>,
{
    eventually_within(PATIENCE, what, check).await;
}

/// [`eventually`], for something that can take up to `limit` of simulated
/// time, such as a redial after a failed one. (How far simulated time gets in
/// [`PATIENCE`] of real time depends on the machine.) The longer it can take,
/// the less often it looks: each look costs real time, and other tests' CPU.
pub async fn eventually_within<F, Fut>(limit: Duration, what: &str, mut check: F)
where
    F: FnMut() -> Fut,
    Fut: Future<Output = bool>,
{
    let start = std::time::Instant::now();
    let simulated = tokio::time::Instant::now();
    loop {
        if check().await {
            return;
        }
        let (real, simulated) = (start.elapsed(), simulated.elapsed());
        assert!(
            real < PATIENCE || simulated < limit,
            "timed out waiting for {what}, after {real:?} ({simulated:?} simulated)"
        );
        tokio::time::sleep(limit / 4000).await;
    }
}

/// Waits until every member has the same, readable map.
pub async fn converge(members: &[&Member]) {
    eventually("the members to converge", || async {
        let mut states = Vec::new();
        for m in members {
            match m.state().await {
                Ok(state) => states.push(state),
                Err(MemberError::Read(_)) => return false,
                Err(e) => panic!("{e}"),
            }
        }
        states.windows(2).all(|w| w[0] == w[1])
    })
    .await;
}

/// Waits for the next status event matching `wanted`, skipping others.
pub async fn next_matching(
    status: &mut broadcast::Receiver<Status>,
    what: &str,
    wanted: impl Fn(&Status) -> bool,
) -> Status {
    let wait = async {
        loop {
            match status.recv().await {
                Ok(s) if wanted(&s) => return s,
                Ok(_) | Err(broadcast::error::RecvError::Lagged(_)) => {}
                Err(broadcast::error::RecvError::Closed) => panic!("status closed"),
            }
        }
    };
    tokio::time::timeout(PATIENCE, wait)
        .await
        .unwrap_or_else(|_| panic!("timed out waiting for {what}"))
}

/// Whether `member` currently sees `peer` in `state` (compared by kind).
pub fn peer_is(member: &Member, peer: &polarized_runtime::OnionAddr, kind: Kind) -> bool {
    member
        .peers()
        .get(peer)
        .is_some_and(|p| kind.matches(&p.state))
}

#[derive(Debug, Clone, Copy)]
pub enum Kind {
    Connected,
    OnlineIndirect,
    Unreachable,
    Refused,
}

impl Kind {
    pub fn matches(self, state: &PeerState) -> bool {
        matches!(
            (self, state),
            (Kind::Connected, PeerState::Connected)
                | (Kind::OnlineIndirect, PeerState::OnlineIndirect)
                | (Kind::Unreachable, PeerState::Unreachable { .. })
                | (Kind::Refused, PeerState::Refused(_))
        )
    }
}

/// Logs `installation` in as character `id`.
pub async fn log_in(installation: &Installation, id: u64, name: &str) {
    let character = Character {
        id,
        name: name.to_owned(),
    };
    installation
        .update_characters(move |list| list.push(character))
        .await
        .unwrap();
}

/// An invite to `member`'s map that lists only `member`.
pub async fn invite_to(member: &Member) -> Invite {
    let invite = member.invite().await.unwrap();
    let only = vec![invite.addresses()[0].clone()];
    Invite::new(
        invite.map_id(),
        invite.secret().clone(),
        name("Chain"),
        only,
    )
    .unwrap()
}

/// Changes the record (`map.json`) of the only map in the closed
/// installation at `dir`.
pub fn edit_record(dir: &Path, edit: impl FnOnce(&mut MapRecord)) {
    let dir = DataDir::open(dir).unwrap();
    let mut map = dir.maps().unwrap().pop().unwrap();
    map.update_record(edit).unwrap();
}

/// What the only map in the closed installation at `dir` has in `map.json`.
pub fn read_record(dir: &Path) -> MapRecord {
    let dir = DataDir::open(dir).unwrap();
    dir.maps().unwrap().pop().unwrap().record().clone()
}

/// An invite to the map `invite` is for, with another name, that lists
/// `addresses` instead.
pub fn listing(invite: &Invite, addresses: &[&OnionAddr]) -> Invite {
    let addresses = addresses.iter().map(|a| (*a).clone()).collect();
    let (map_id, secret) = (invite.map_id(), invite.secret().clone());
    let mut listing = Invite::new(map_id, secret, name("Another name"), addresses).unwrap();
    if let Some(policy) = invite.policy() {
        listing = listing.with_policy(policy.clone());
    }
    if let Some(owner) = invite.owner_key() {
        listing = listing.with_owner_key(owner);
    }
    listing
}

/// Joins with a further `invite` to a map `installation` is in: how many
/// addresses that added.
pub async fn add_addresses(installation: &Installation, invite: Invite) -> usize {
    match installation.join(invite).await.unwrap().outcome {
        JoinOutcome::AddedAddresses(added) => added,
        JoinOutcome::NewMap => panic!("it was in the map already"),
    }
}

/// Changes the document of the only map in the closed installation at `dir`,
/// as one of its members could at any time.
pub fn edit_document(dir: &Path, edit: impl FnOnce(&mut MapDocument)) {
    let dir = DataDir::open(dir).unwrap();
    let mut map = dir.maps().unwrap().pop().unwrap();
    let id = DocumentId {
        map_id: map.record().map_id,
        epoch: map.record().epoch.unwrap(),
    };
    let stored = map.load().unwrap().unwrap();
    let actor = map.record().actor_id.clone();
    let mut doc = MapDocument::load(id, actor, &stored.snapshot).unwrap();
    for change in &stored.changes {
        doc.load_incremental(change).unwrap();
    }
    edit(&mut doc);
    map.compact(&doc.save()).unwrap();
}

/// Puts these on the roster of the only map in the closed installation at
/// `dir`: characters, each with its member's address.
pub fn add_to_roster(dir: &Path, entries: &[(&str, u64)]) {
    edit_document(dir, |doc| {
        for (member, character_id) in entries {
            doc.add_to_roster(&RosterEntry {
                character_id: *character_id,
                name: format!("Pilot {character_id}"),
                member: (*member).to_owned(),
                joined_at: Timestamp(1),
            })
            .unwrap();
        }
    });
}

/// Character `id`, online.
pub fn pilot(id: u64) -> CharacterPresence {
    CharacterPresence {
        character_id: id,
        name: format!("Pilot {id}"),
        online: true,
        system: Reported::Known(SystemId(31000001)),
        ship: Reported::Unknown,
    }
}
