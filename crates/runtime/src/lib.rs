//! Polarized runtime: runs every map an installation belongs to (ADR 0007).
//!
//! `app` and the later headless member depend on this crate alone for maps.
//! It has no Tauri, ESI or UI code.
//!
//! # Use
//!
//! ```no_run
//! # async fn demo() -> Result<(), Box<dyn std::error::Error>> {
//! use polarized_core::{MapName, System, SystemId, Timestamp};
//! use polarized_runtime::{Installation, Offline, Status};
//!
//! let installation = Installation::open("/path/to/data", Offline).await?;
//! let member = installation.create_map(MapName::new("Home".into())?).await?;
//! let mut status = member.status();
//! member.put_system(System::new(SystemId(31000001), Timestamp(0))).await?; // on disk now
//! let Ok(Status::Changed { heads }) = status.try_recv() else { unreachable!() };
//! let state = member.state().await?;
//! installation.shutdown().await?;
//! # Ok(()) }
//! ```
//!
//! - [`Installation::open`] takes a data directory (see `polarized-store`)
//!   and a [`Transport`], loads every map in it and returns with each one
//!   editable (offline first). With [`Offline`], which never connects, the
//!   installation is a single-player mapper.
//! - Each map is a [`Member`]: a cheap, cloneable handle to **one actor task**
//!   that exclusively owns the map's document and files. Edits, reads and
//!   peers' sync messages reach it over a channel, never through a shared
//!   lock.
//! - Edits return once persisted and send one [`Status::Changed`] each.
//! - Auto-mapping: [`Member::record_jump`] adds a character's jump when it
//!   went through a wormhole (`core`'s `should_map_jump`, given gate data
//!   such as `polarized-sde`'s). Each character has a switch per map
//!   ([`Member::is_switched_on`], [`Member::set_switch`]), kept in the map's
//!   `map.json`; the caller only records jumps into maps the character is
//!   switched on for.
//! - [`Installation::settings`] and [`Installation::update_settings`] read and
//!   write the installation-wide [`Settings`], such as the app's active map.
//!   [`Installation::characters`] and [`Installation::update_characters`] do
//!   the same for the logged-in [`Character`]s (ID and name only).
//! - [`Installation::shutdown`] compacts every map and stops its actor, within
//!   [`SHUTDOWN_TIMEOUT`].
//!
//! Persistence (ADR 0005): each change goes into its own file before the edit
//! returns. After more than [`polarized_store::MAX_CHANGE_FILES`] change files,
//! and on clean shutdown, the actor folds them into a new snapshot. On open,
//! change files left by a crash are applied again.
//!
//! # Sharing a map
//!
//! - [`Member::invite`] gives an [`Invite`] listing this member's onion
//!   address first, then its known peers, the most recently connected
//!   first (kept in that order in `map.json`, so it survives restarts).
//! - [`Installation::join`] writes the map's directory (secret, onion
//!   nickname, actor ID, the invite's addresses as known peers) at once and
//!   starts a member with no document. Characters start switched off. The
//!   epoch of the first peer to accept it is adopted; nothing from a peer
//!   reaches disk before that `Accept`.
//! - Every map listens on the transport and, once its service is up, dials
//!   other members until it has about [`TARGET_SESSIONS`] sessions (see
//!   [Who connects to whom](#who-connects-to-whom)). There is one session per
//!   peer; when both sides dial at once, the connection dialed by the smaller
//!   onion address is kept.
//! - After `Accept`, Automerge sync messages go both ways until neither side
//!   has anything left to send, and again once the map changes. Incoming
//!   changes are persisted once per message; each peer's sync state is kept
//!   in `epochs/<seq>-<id>/sync/<onion address>.bin`, so the next session
//!   carries on where the last one stopped.
//! - A peer is sent at most one sync message per [`SYNC_INTERVAL`], after a
//!   burst of [`SYNC_BURST`], whether or not it has answered the last one.
//!   Changes in between go together in the next one. So a change on a quiet
//!   map goes at once, and a busy map over a slow connection doesn't fill it
//!   with messages.
//! - A peer that sends too fast is slowed down, against bugs and overload
//!   rather than malice (#28). A session reads its next message only once
//!   the actor has handled the last one, so a peer has at most one in the
//!   queue it shares with this member's own edits. It also takes at most
//!   one message per [`MESSAGE_INTERVAL`], of whatever type, after a burst
//!   of [`MESSAGE_BURST`]. Past either, reading waits, and the transport
//!   holds the peer back: no message is dropped for it (presence has its
//!   own, stricter rate) and the session stays open. Writing, and a gated
//!   map's token checks and lapses, carry on meanwhile.
//! - A session closes [`IDLE_TIMEOUT`] after the last bytes from its peer,
//!   without a goodbye, and the peer is redialed as after any lost
//!   connection. Part of a message counts, since a big one can take minutes
//!   over Tor; time spent slowing the peer down doesn't count as its
//!   silence. Heartbeats (see [Presence](#presence)) keep a quiet session
//!   open. Until then, a peer that comes back may be turned away as a
//!   duplicate (ADR 0006).
//! - The status stream reports each peer's [`PeerState`] and
//!   [`Status::Synced`]; [`Member::peers`] has the current picture. A peer
//!   on another epoch is only reported as refused.
//! - [`Installation::leave`] stops the map, takes its onion service down,
//!   asks the transport to forget it and deletes `maps/<map_id>/`. The
//!   connected members hear of it only through the roster, which it takes
//!   its characters off first, and that it is gone from the online list.
//!
//! # Who connects to whom
//!
//! Members pass on to each other who is online in the map, and connect to
//! each other from that (ADR 0022).
//!
//! - Known peers are the invite's addresses plus every address that
//!   completed a handshake. Addresses only heard of from others are saved
//!   too, at most [`MAX_HEARD_OF`] and for [`HEARD_OF_FOR`], but apart. The
//!   map's roster gives more, of which at most [`MAX_ROSTER_ADDRESSES`] are
//!   considered. Neither are shown until they connect.
//! - With no more than [`TARGET_SESSIONS`] other members online, each member
//!   connects to all of them. Above that, it dials the [`RING_NEIGHBOURS`]
//!   whose addresses come after its own, and random others up to the target.
//!   While it has fewer sessions, it also tries known peers and saved
//!   addresses that nobody lists as online, and every [`PROBE_INTERVAL`] or
//!   so it tries one even with enough. So it does with known peers that
//!   refused it or that it dropped, whenever they may be dialed again.
//! - Addresses that only the roster has come last, and only while there are
//!   too few sessions. They are dialed at most [`ROSTER_DIALS`] at once, and
//!   one per [`ROSTER_DIAL_INTERVAL`] after a burst of [`ROSTER_DIAL_BURST`].
//!   The one every [`PROBE_INTERVAL`] can be one of them too, besides that.
//!   In a map with an ACL, only those with a character on it are.
//! - A member takes up to [`MAX_SESSIONS`]. It closes those above the target
//!   after [`SURPLUS_GRACE`] (or at once, to make room at the limit), and says
//!   why. Such a peer is
//!   [`PeerState::OnlineIndirect`], as is any known peer that others say is
//!   online.
//! - A peer that can't be reached is dialed again after [`REDIAL_INTERVAL`],
//!   then ever less often, up to [`MAX_REDIAL_INTERVAL`]. That starts over
//!   when it connects, when a peer starts listing it as online, and when the
//!   computer wakes up.
//! - Peers can make addresses up. Besides that one every
//!   [`PROBE_INTERVAL`], those only heard of are dialed at most
//!   [`HEARD_OF_DIALS`] at once, and one per [`HEARD_OF_DIAL_INTERVAL`] after
//!   a burst of [`HEARD_OF_DIAL_BURST`], and each goes through the whole
//!   handshake.
//!
//! # Roster
//!
//! The map lists every character switched on in it ([`RosterEntry`], ADR
//! 0017). Each member adds its own, named as in [`Installation::characters`],
//! the first time [`Member::set_switch`] switches them on, and on start any
//! that are missing. That needs its onion address, so it waits for the map's
//! service, and a map opened [`Offline`] gets no entries.
//!
//! # Gated maps
//!
//! Each gated map keeps a cache of its characters' corporations and
//! alliances (ADR 0014), in `maps/<map_id>/affiliations.json`.
//! [`Member::check_affiliations`] tests characters against the access
//! policy ([`AccessPolicy`]) through it, asking the [`AffiliationLookup`]
//! (ESI, from the app) only about characters without a fresh entry, and
//! keeps passing a character checked under [`AFFILIATION_GRACE`] ago while
//! ESI is down.
//!
//! The handshake's gate step (ADR 0014) runs with the
//! [`GateServices`] given to [`Installation::open_with_gate`] (ESI and SSO,
//! from the app): each side shows a gate token for every character switched
//! on for the map ([`Member::switched_on`]) and checks the other's, through
//! the cache. A peer none of whose characters pass is refused
//! ([`RefusalReason::OurCharactersRefused`] on its side,
//! [`RefusalReason::TheirCharactersRefused`] on ours) and never becomes a
//! known peer. Before `Accept`, only the affiliation cache and, in a map
//! with an owner key, the peer's signed snapshots are written: those come
//! before the gate step, and each is checked against the owner key the map
//! was created or joined with.
//!
//! A gated map created from now on has an owner key (ADR 0018): its
//! creator's signing key, carried in v3 invites and bound into the
//! handshake key. Each member keeps the signed snapshots of the owner,
//! managers, ACL and homes in `map.json`, shows them to every peer in the
//! handshake, and sends each change to every connected peer (see
//! [`Member::insert_snapshots`], [`Member::edit_acl`], [`Member::roles`]).
//! While the ACL in force is on, the gate also needs a character to be on
//! it ([`Member::admits`]): one that isn't is refused as
//! `GateReason::NotAdmitted` without an ESI lookup. A new ACL drops the
//! live peers' characters it leaves out at once, and a peer left with none
//! is dropped and forgotten (not redialed). A gated map from before has no
//! owner key and keeps speaking v2.
//!
//! The homes of a map with an owner key are signed snapshots too: only the
//! owner and the managers change them ([`Member::add_home`],
//! [`Member::remove_home`], [`Member::may_edit_homes`]), and what every read
//! and edit of the map uses is the signed list in force, whatever the
//! document says; the document's homes count only until there is one. A signer copies its list into the document for clients
//! from before this. In a map without an owner key the homes are in the
//! document and any member edits them.
//!
//! The same members rename the map ([`Member::rename`],
//! [`Member::may_rename`]), but only their own app enforces that: the name
//! stays in the document, unsigned.
//!
//! One module, `peer_characters`, decides which of a peer's characters
//! pass, what is shown for each ([`Member::peer_gate_characters`]) and when
//! the peer is dropped, from the handshake's check until the session has
//! ended. The session and the map's network task hand it what happens (a
//! token checked or lapsed, a re-check, a character switched off), and it
//! tests the ACL in force each time. Whatever the reason for a drop, the
//! network task carries it out in one place, and the first reason stands.
//!
//! The runtime decides which of this member's own characters may be on:
//! [`Member::set_switch`] switches one on only if it is on the ACL, passes
//! the access policy and has a login to prove it with, or says why not
//! ([`SwitchError`]). It switches off a character that a re-check finds
//! outside the policy or a new ACL leaves out, and reports it
//! ([`Status::CharacterSwitchedOff`]); one that only can't be checked stays
//! on. [`Installation::join_switched_on`] applies the rule to an invite
//! ([`check_to_join`]), and [`check_policy`] tests characters against a
//! policy alone.
//!
//! During the session (ADR 0014), each side renews its tokens before
//! they expire, and a character switched on or off with
//! [`Member::set_switch`] reaches live peers (`GateToken`, `GateForget`)
//! without a reconnect. Only a peer's characters that currently pass are
//! shown in [`Member::presence`] and passed on; one whose token lapses is
//! dropped, and a peer left with none is disconnected. The characters of
//! members this one isn't connected to are shown if the ACL lists them:
//! those that passed them on checked them (ADR 0022). A member with no gate character
//! switched on (from the start, or once it switches off its last one) is
//! disconnected from the map's peers: it neither dials nor accepts them
//! until one is switched on again, and keeps its copy. In a map with an
//! owner key it still dials its known peers every
//! [`ROLES_FETCH_INTERVAL`], and at start, only to fetch their signed
//! snapshots (ADR 0018), so it learns of an ACL that lets one of its
//! characters back in. A member none of
//! whose characters can get a gate token right now shows a peer none: it
//! ends the handshake on its own side ([`RefusalReason::NoGateToken`]) and
//! dials again as usual. A peer's
//! jumps reach the map as ordinary sync, with no character on them, so
//! they can't be told apart per character.
//!
//! # Presence
//!
//! Members show each other their characters (Decide: presence, #30), in
//! memory only: presence never reaches the map or the disk.
//!
//! - [`Member::set_presence`] sets this member's own characters switched on
//!   for the map. Each peer gets them right after `Accept` (before any sync
//!   message), on change (at most once per [`PRESENCE_INTERVAL`]) and every
//!   [`PRESENCE_HEARTBEAT`]. When the map stops (quit, leave), each peer is
//!   told that this member is gone.
//! - They travel in the online list (ADR 0022): each member's last report,
//!   which members pass on to each other once, with its age. So a member's
//!   characters also reach those not connected to it.
//! - [`Member::presence`] is a watch stream of the other members' characters
//!   ([`PeerCharacter`]), each once, even if several members report it
//!   ([`PeerCharacter::peer`] says from which one it is then).
//!   A member's characters go stale [`PRESENCE_STALE_AFTER`] it made its last
//!   report, or as soon as its connection to this one drops, and are removed
//!   [`PRESENCE_EXPIRES_AFTER`] it.
//! - Lists from a peer that come faster than one per [`PRESENCE_INTERVAL`],
//!   after a burst of [`PRESENCE_BURST`], are dropped. An oversized one
//!   closes the session. Besides known and connected peers, at most
//!   [`MAX_LISTED`] members are held, and at most [`MAX_LISTED_BY_ONE`] of
//!   them because of one peer alone.
//!
//! # Kills
//!
//! Each map holds New Eden's recent kills from zKillboard (ADR 0019), in
//! memory only: they never reach the map or the disk. It holds them all,
//! wherever they happened, so a system added later shows its kills at once.
//!
//! - [`FeedTurns`] reads the feed for all of an installation's maps when it
//!   is this installation's turn: only while one of them has no other member
//!   reading it (ADR 0020). The app and the always-on member give it
//!   zKillboard's feed as a [`KillFeed`](kill_feed::KillFeed) and call it as
//!   time passes; an installation without it reads nothing. A kill that was recent when it
//!   was uploaded reaches every map, and maps created or joined later.
//! - A gated map with no character switched on
//!   ([`Member::is_disconnected`]) is no reason to read, and gets no kills.
//!   Switching one on is like starting up, and the map gets the recent
//!   kills read for the other maps meanwhile.
//! - Members pass kills on to each other. On connecting, each sends the
//!   other all the map's kills it holds, then each new one, also those it
//!   got from a third member, and the highest number of the feed known to
//!   have been read. What is heard in a map stays in that map.
//! - Kills from peers aren't checked. Those that are too old, more than
//!   [`MAX_KILL_AHEAD`] in the future or impossible are dropped, and so are
//!   messages that come faster than one per [`KILLS_INTERVAL`], after a
//!   burst of [`KILLS_BURST`]. While some of a peer's are missing because of
//!   that, its numbers count for nothing. An oversized message closes the
//!   session.
//! - [`Member::kills`] is a watch stream of the map's kills ([`Kills`]), at
//!   most the [`MAX_KILLS`] newest.
//! - [`Installation::age_out_kills`] drops the kills that are too old. Call
//!   it as time passes, whether or not anything is read:
//!   [`keep_ageing_kills`] does.

use std::collections::BTreeMap;
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use polarized_core::{
    ActorId, DocumentId, LoadError, MapDocument, ReadError, SigningKey, Snapshot,
};
use polarized_store::{DataDir, InstallationRecord, MapFiles, MapRecord, MapSecret};
use tokio::task::JoinHandle;

mod affiliation;
mod connections;
mod dropped;
mod feed_turns;
mod gate;
mod heard_of;
mod homes;
mod idle;
pub mod kill_feed;
mod kill_sharing;
mod kills;
mod map_destinations;
mod member;
mod network;
mod offline;
mod online_sharing;
mod pace;
mod peer_characters;
mod presence;
mod roles;
mod roster;
mod roster_addresses;
mod switching;
mod unix_millis;
mod web_picture;

#[cfg(feature = "fixtures")]
pub use affiliation::AffiliationCache;
pub use affiliation::{
    AFFILIATION_FRESH_FOR, AFFILIATION_GRACE, AffiliationLookup, CachedAffiliation,
    CharacterAffiliation, Checked, LookedUp, LookupUnreachable, Verdict,
};
pub use connections::{
    HEARD_OF_DIAL_BURST, HEARD_OF_DIAL_INTERVAL, HEARD_OF_DIALS, MAX_REDIAL_INTERVAL, MAX_SESSIONS,
    PROBE_INTERVAL, PROBE_SPREAD, RING_NEIGHBOURS, ROSTER_DIAL_BURST, ROSTER_DIAL_INTERVAL,
    ROSTER_DIALS, SURPLUS_GRACE, TARGET_SESSIONS,
};
pub use dropped::{DroppedPeer, FORGET_AFTER};
pub use feed_turns::{FeedTurns, KillSource, NO_NEWS_AFTER, WAIT_SPREAD};
pub use gate::{
    GATE_RENEW_BEFORE, GateServices, GateTokenCheck, LoginsUnreadable, OwnToken, RecheckTiming,
    TokenRejected, VerifiedToken,
};
pub use heard_of::{HEARD_OF_FOR, MAX_FROM_ONE_PEER, MAX_HEARD_OF};
pub use homes::HomesRefused;
pub use idle::IDLE_TIMEOUT;
pub use kill_sharing::{KILLS_BURST, KILLS_INTERVAL, KILLS_SENT_BURST, KILLS_SENT_INTERVAL};
use kills::OwnKills;
pub use kills::{Kills, MAX_KILL_AHEAD, MAX_KILLS, keep_ageing_kills};
pub use map_destinations::{MAX_MAP_DESTINATIONS, MapDestinationsRefused};
pub use member::{Member, PeerState, PeerStatus, RefusalReason, ScanApplied, Status, UnusableScan};
pub use network::{REDIAL_INTERVAL, ROLES_FETCH_INTERVAL};
pub use offline::Offline;
pub use pace::{MESSAGE_BURST, MESSAGE_INTERVAL, SYNC_BURST, SYNC_INTERVAL};
pub use polarized_core::{
    AccessPolicy, Cascade, CascadeError, Connection, ConnectionChoice, ConnectionId, EditError,
    EndFacts, EndNarrowing, Entered, Entry, EntryAction, EntryId, EolStage, Epoch, Estimate,
    GateGraph, HoleSpawns, HoleType, HoleTypeInfo, HoleTypes, ImportPlan, ImportSwitch,
    InvalidConnectionId, InvalidHoleType, InvalidMapId, InvalidMapName, InvalidSigId, Kill,
    KillmailId, LastHome, LedTo, Listings, MapId, MapName, MapRoles, MapState, MappedJump, Mark,
    MarkOp, Marked, MassState, MissingCascade, Narrowing, Note, Ownership, PairFacts, PasteScope,
    Possible, Preference, Provenance, RECENT_KILL, Removal, Removed, RemovedMapDestination,
    Repoint, Report, ReportWritten, Resolved, Retire, Retirement, RoleSnapshots, RosterEntry,
    Route, RouteSettings, Routes, RoutesTo, ScanGroup, Security, SigId, Signature, SignatureGroup,
    SignatureKey, SigningPublicKey, Size, Skip, SkippedLine, Space, Step, SystemClasses, SystemId,
    TargetClass, Timestamp, Unpinned, Wormhole, cascade_removal, cascade_removal_from,
    check_lead_to, claim_suggestions, claimants, claimed_by, classify, conflict_cascade,
    conflict_losers, connection_size, end_candidates, entry_of, estimate, eve_scout_actor,
    founded_in, founded_on, hole_type_class, hole_type_matches, import_on, is_claimed,
    is_conflicting, is_listed, is_shown, jump_candidates, jumps_from, listed_as,
    looks_like_scanner_paste, merged_connection, merged_twin, missing_cascade, narrow,
    narrow_connection, narrow_signature, open_connections, pair_info, repoint_cascade, shown_as,
    shown_connections, signature_cascade, signature_estimate, signature_expires_at,
    sparing_signatures, stands_alone, unknown_systems,
};
pub use polarized_core::{Acl, InvalidSnapshot};
pub use polarized_net::{
    BoxFuture, BoxedStream, CharacterPresence, GateReason, Invite, InviteError, Listener,
    MAX_GATE_CHARACTERS, MemoryNetwork, MemoryTransport, OnionAddr, PeerVersion, Reported, Ship,
    Transport,
};
pub use polarized_store::{
    Character, KillsChoice, MAX_WARNING_RANGE, PresenceShown, RouteEol, RouteMass, Settings,
    ShipShown, SmallestHole, StoreError,
};
pub use presence::{
    MAX_LISTED, MAX_LISTED_BY_ONE, MAX_SHIP_NAME, PRESENCE_BURST, PRESENCE_EXPIRES_AFTER,
    PRESENCE_HEARTBEAT, PRESENCE_INTERVAL, PRESENCE_STALE_AFTER, PeerCharacter,
};
pub use roles::{AclEdit, SignError};
pub use roster_addresses::MAX_ROSTER_ADDRESSES;
pub use switching::{
    OffReason, PolicyCheck, PolicyChecks, SwitchError, check_policy, check_to_join,
};

/// How long [`Installation::shutdown`] waits for every map to stop.
pub const SHUTDOWN_TIMEOUT: Duration = Duration::from_secs(5);

/// How long [`Installation::leave`] waits for the connected peers to get the
/// roster without this member's characters: a few round trips over Tor.
pub const LEAVE_ROSTER_TIMEOUT: Duration = Duration::from_secs(5);

/// One copy of the app on one machine, with its own data directory, running
/// every map it belongs to.
///
/// Methods take `&self`, so it can sit in shared app state. Holds the data
/// directory's `LOCK` until [`Installation::shutdown`] (or until it and every
/// [`Member`] are dropped).
pub struct Installation {
    state: Mutex<State>,
    transport: Arc<dyn Transport>,
    gate: Arc<dyn GateServices>,
    /// The kills this installation read itself, for its maps and those to
    /// come (see [`kills`]). Its members share it. Locked after `state`.
    own_kills: Arc<Mutex<OwnKills>>,
}

impl fmt::Debug for Installation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Installation")
            .field("state", &self.state)
            .finish_non_exhaustive()
    }
}

#[derive(Debug)]
struct State {
    /// `None` once shut down.
    data_dir: Option<Arc<DataDir>>,
    /// `installation.json` as it was at shutdown, once `data_dir` is gone.
    record_at_shutdown: InstallationRecord,
    members: BTreeMap<MapId, Running>,
}

/// A running map: its actor, its network task and its roster task.
#[derive(Debug)]
struct Running {
    member: Member,
    task: JoinHandle<Result<(), StoreError>>,
    network: JoinHandle<()>,
    /// Adds this member's characters to the roster; stops with the network.
    roster: JoinHandle<()>,
    /// Tells the network side to stop.
    closing: tokio::sync::watch::Sender<bool>,
    nickname: String,
}

impl Running {
    /// Asks the network side to stop: each session tells its peer that this
    /// member is gone, then closes.
    fn begin_stop_network(&self) {
        self.closing.send_replace(true);
    }

    /// Stops the network side: the listener goes down and every session
    /// closes, after saying goodbye if that is done by `deadline`.
    async fn stop_network(&mut self, deadline: tokio::time::Instant) {
        self.begin_stop_network();
        if tokio::time::timeout_at(deadline, &mut self.network)
            .await
            .is_err()
        {
            self.network.abort();
            let _ = (&mut self.network).await;
        }
    }
}

/// When a network side asked to stop now gives up saying goodbye.
fn goodbye_deadline() -> tokio::time::Instant {
    tokio::time::Instant::now() + network::GOODBYE_TIMEOUT
}

impl Installation {
    /// Opens the installation in `data_dir`, creating it if needed, and starts
    /// every map in it, each listening and dialing on `transport`.
    ///
    /// Works fully offline: it returns once the maps are loaded from disk,
    /// without waiting for the transport. Fails if another installation has
    /// the directory open ([`OpenError::Locked`]) or it was written by a newer
    /// version ([`OpenError::NewerFormat`]).
    ///
    /// Gated maps' members can't pass the gate: see
    /// [`open_with_gate`](Self::open_with_gate).
    pub async fn open(
        data_dir: impl Into<PathBuf>,
        transport: impl Transport,
    ) -> Result<Self, OpenError> {
        Self::open_with_gate(data_dir, transport, gate::NoGateServices).await
    }

    /// [`open`](Self::open), with `gate` to show this member's gate
    /// characters to a gated map's peers and to check theirs.
    pub async fn open_with_gate(
        data_dir: impl Into<PathBuf>,
        transport: impl Transport,
        gate: impl GateServices + 'static,
    ) -> Result<Self, OpenError> {
        let transport: Arc<dyn Transport> = Arc::new(transport);
        let gate: Arc<dyn GateServices> = Arc::new(gate);
        let root = data_dir.into();
        let (dir, maps) = tokio::task::spawn_blocking(move || {
            let dir = DataDir::open(root)?;
            let maps = dir
                .maps()?
                .into_iter()
                .map(|files| Ok((load_document(&files)?, files)))
                .collect::<Result<Vec<_>, OpenError>>()?;
            Ok::<_, OpenError>((dir, maps))
        })
        .await
        .expect("opening the data directory panicked")?;

        let dir = Arc::new(dir);
        let own_kills = Arc::default();
        let members = maps
            .into_iter()
            .map(|(doc, files)| {
                let running = start(doc, files, &dir, &transport, &gate, &own_kills);
                (running.member.map_id(), running)
            })
            .collect();
        Ok(Self {
            state: Mutex::new(State {
                data_dir: Some(dir),
                record_at_shutdown: InstallationRecord::default(),
                members,
            }),
            transport,
            gate,
            own_kills,
        })
    }

    /// Every map this installation is in, ordered by map ID.
    pub fn members(&self) -> Vec<Member> {
        self.lock()
            .members
            .values()
            .map(|r| r.member.clone())
            .collect()
    }

    /// The member for `map_id`, if this installation is in that map.
    pub fn member(&self, map_id: MapId) -> Option<Member> {
        self.lock().members.get(&map_id).map(|r| r.member.clone())
    }

    /// Keeps what this installation read from zKillboard itself, for each of
    /// its maps and those to come: `number`'s file, with `kill` if it had a
    /// recent one, and every file since `after` (see [`Kills::read`]). A
    /// disconnected gated map gets it once it is connected again.
    pub(crate) fn keep_read(&self, kill: Option<Kill>, number: u64, after: Option<u64>) {
        let state = self.lock();
        // Held until every map has it, so a map that is connected again
        // meanwhile either has it with the rest or gets it here.
        let mut own_kills = self.own_kills();
        own_kills.read(kill, number, after);
        for running in state.members.values() {
            if !running.member.is_disconnected() {
                running.member.kills_read(kill, number, after);
            }
        }
    }

    /// Drops the kills that aren't recent any more at `at`, the time now,
    /// from every map. Nothing else does, so call it as time passes, as
    /// [`keep_ageing_kills`] does.
    pub fn age_out_kills(&self, at: SystemTime) {
        let at = timestamp(at);
        let state = self.lock();
        self.own_kills().age_out(at);
        for running in state.members.values() {
            running.member.age_out_kills(at);
        }
    }

    /// Test fixture: has this installation judge the kills it hears by a
    /// clock that is this many milliseconds ahead, or behind if negative.
    /// Built only with the `fixtures` feature.
    #[cfg(feature = "fixtures")]
    pub fn set_clock_ahead(&self, millis: i64) {
        self.own_kills().clock_ahead = millis;
    }

    fn own_kills(&self) -> MutexGuard<'_, OwnKills> {
        self.own_kills.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The installation's settings (`installation.json`).
    pub fn settings(&self) -> Settings {
        self.installation_record().settings
    }

    /// Changes the installation's settings with `change`, writes them to disk
    /// and gives what `change` returned. If the write fails, the settings are
    /// unchanged.
    pub async fn update_settings<T: Send + 'static>(
        &self,
        change: impl FnOnce(&mut Settings) -> T + Send + 'static,
    ) -> Result<T, SettingsError> {
        self.update_record(move |record| change(&mut record.settings))
            .await
    }

    /// The characters logged in on this installation (ID and name only; their
    /// tokens are in the OS keychain, or on an always-on member, its gate
    /// tokens in a file only its user can read).
    pub fn characters(&self) -> Vec<Character> {
        self.installation_record().characters
    }

    /// The characters logged in on the installation in `data_dir`, read
    /// without opening it: nothing is locked or written, and an
    /// installation that doesn't exist yet has none. For checks made
    /// before deciding to open it; another process may change the list
    /// right after.
    pub fn characters_at(data_dir: &Path) -> Result<Vec<Character>, OpenError> {
        Ok(polarized_store::peek_installation(data_dir)?.characters)
    }

    /// Whether the installation in `data_dir` is in the map `map_id`, found
    /// out as [`characters_at`](Self::characters_at) reads the characters.
    pub fn is_in_map_at(data_dir: &Path, map_id: MapId) -> Result<bool, StoreError> {
        polarized_store::peek_map(data_dir, map_id)
    }

    /// Changes the list of characters with `change` and writes it to disk
    /// before returning. If the write fails, the list is unchanged.
    pub async fn update_characters(
        &self,
        change: impl FnOnce(&mut Vec<Character>) + Send + 'static,
    ) -> Result<(), SettingsError> {
        self.update_record(move |record| change(&mut record.characters))
            .await
    }

    fn installation_record(&self) -> InstallationRecord {
        let state = self.lock();
        match &state.data_dir {
            Some(dir) => dir.installation(),
            None => state.record_at_shutdown.clone(),
        }
    }

    async fn update_record<T: Send + 'static>(
        &self,
        change: impl FnOnce(&mut InstallationRecord) -> T + Send + 'static,
    ) -> Result<T, SettingsError> {
        let dir = self
            .lock()
            .data_dir
            .clone()
            .ok_or(SettingsError::ShutDown)?;
        let changed = tokio::task::spawn_blocking(move || dir.update_installation(change))
            .await
            .expect("writing installation.json panicked")?;
        Ok(changed)
    }

    /// Creates a new map named `name`, with a fresh random map ID, map secret,
    /// actor ID and onion nickname, and starts its member. No character is
    /// switched on for it. The map is on disk when this returns.
    pub async fn create_map(&self, name: MapName) -> Result<Member, CreateMapError> {
        self.create_map_for(name, &[]).await
    }

    /// [`create_map`](Self::create_map) with `characters` switched on from
    /// the start, so none of their jumps is missed. Every other character,
    /// including any logged in later, starts switched off.
    pub async fn create_map_for(
        &self,
        name: MapName,
        characters: &[u64],
    ) -> Result<Member, CreateMapError> {
        self.create(name, characters, None).await
    }

    /// [`create_map_for`](Self::create_map_for) for a gated map
    /// (ADR 0014): `policy` is kept in the map's record, copied into every
    /// invite, and bound into the handshake key, so only members holding the
    /// same policy sync.
    ///
    /// `characters` aren't checked, unlike in
    /// [`Member::set_switch`]: the app creates a gated map with none
    /// switched on.
    pub async fn create_gated_map_for(
        &self,
        name: MapName,
        policy: AccessPolicy,
        characters: &[u64],
    ) -> Result<Member, CreateMapError> {
        self.create(name, characters, Some(policy)).await
    }

    async fn create(
        &self,
        name: MapName,
        characters: &[u64],
        policy: Option<AccessPolicy>,
    ) -> Result<Member, CreateMapError> {
        if policy.is_some() && characters.len() > MAX_GATE_CHARACTERS {
            return Err(CreateMapError::TooManyCharacters {
                max: MAX_GATE_CHARACTERS,
            });
        }
        let dir = self
            .lock()
            .data_dir
            .clone()
            .ok_or(CreateMapError::ShutDown)?;

        let map_id = MapId(random());
        let actor_id = ActorId(random::<16>().to_vec());
        let mut doc = MapDocument::create(map_id, name, actor_id.clone());
        // A gated map's creator is its founding owner (ADR 0018).
        let roles = policy.as_ref().map(|_| {
            let key = SigningKey::generate();
            let mut record = roles::RolesShared::record(key.public(), &key);
            // Its homes are a signed list from the start, with none yet.
            let homes = MapRoles::new(key.public())
                .sign_homes(&key, Vec::new())
                .expect("an empty home list is valid");
            record.snapshots = vec![Snapshot::Homes(homes).to_bytes()];
            record
        });
        let record = MapRecord {
            map_id,
            epoch: Some(doc.id().epoch),
            onion_nickname: onion_nickname(),
            actor_id,
            secret: MapSecret(random()),
            switches: characters.iter().map(|&c| (c, true)).collect(),
            // The app decides who starts switched on, so a character is
            // never switched on in a second map unasked.
            switch_default: false,
            known_peers: Vec::new(),
            policy,
            gate_drops: Default::default(),
            roles,
            presence_shown: BTreeMap::new(),
            heard_of: Default::default(),
            known_seen: Default::default(),
        };
        let snapshot = doc.save();
        let data_dir = dir.clone();
        let files = tokio::task::spawn_blocking(move || data_dir.create_map(&record, &snapshot))
            .await
            .expect("creating a map panicked")?;
        self.register(doc, files, dir)
            .await
            .ok_or(CreateMapError::ShutDown)
    }

    /// Joins the map `invite` is for: writes the map's directory (its secret,
    /// a new onion nickname and actor ID, and the invite's addresses as known
    /// peers) before returning, and starts its member, which dials those
    /// addresses.
    ///
    /// With an invite to a map this installation is in already, adds the
    /// addresses that are new to the map's known peers instead, and changes
    /// nothing else ([`JoinOutcome::AddedAddresses`]). They are on disk when
    /// this returns, and the member dials them as it does its other known
    /// peers (ADR 0022). An invite that has the map's ID but doesn't
    /// [match](Member::check_invite) it is refused.
    ///
    /// The member has no document until a peer accepts it: until then reads
    /// fail with [`MemberError::Read`] and edits with
    /// [`EditError::NotInitialised`]. Characters start switched off.
    pub async fn join(&self, invite: Invite) -> Result<Joined, JoinError> {
        self.join_with(invite, &[]).await
    }

    /// [`join`](Self::join) with `characters` switched on from the start,
    /// in the same write: the always-on member joins a gated map with its
    /// gate character this way (ADR 0001), and tests use it too.
    ///
    /// In a gated map each is checked first, as switching it on would: it
    /// must pass the invite's access policy and have a login that gives gate
    /// tokens, or
    /// nothing is written and [`JoinError::Refused`] says why
    /// ([`check_to_join`]). The map's ACL can't be checked yet: it arrives
    /// with the first sync, and a character it doesn't list is switched off
    /// then.
    ///
    /// For a map this installation is in already, `characters` are neither
    /// checked nor switched on.
    pub async fn join_switched_on(
        &self,
        invite: Invite,
        characters: &[u64],
    ) -> Result<Joined, JoinError> {
        if self.member(invite.map_id()).is_none()
            && let Some(policy) = invite.policy()
        {
            check_to_join(&*self.gate, policy, characters)
                .await
                .map_err(|(character_id, why)| JoinError::Refused { character_id, why })?;
        }
        self.join_with(invite, characters).await
    }

    async fn join_with(&self, invite: Invite, characters: &[u64]) -> Result<Joined, JoinError> {
        let map_id = invite.map_id();
        if let Some(member) = self.member(map_id) {
            let added = member.add_addresses(&invite).await?;
            let outcome = JoinOutcome::AddedAddresses(added);
            return Ok(Joined { member, outcome });
        }
        let dir = (self.lock().data_dir.clone()).ok_or(JoinError::ShutDown)?;
        let record = MapRecord {
            map_id,
            epoch: None,
            onion_nickname: onion_nickname(),
            actor_id: ActorId(random::<16>().to_vec()),
            secret: MapSecret(invite.secret().0),
            switches: characters.iter().map(|&c| (c, true)).collect(),
            switch_default: false,
            known_peers: invite
                .addresses()
                .iter()
                .map(|a| a.as_str().to_owned())
                .collect(),
            policy: invite.policy().cloned(),
            gate_drops: Default::default(),
            // The joiner's own signing key for the map (ADR 0018).
            roles: invite
                .owner_key()
                .map(|owner| roles::RolesShared::record(owner, &SigningKey::generate())),
            presence_shown: BTreeMap::new(),
            heard_of: Default::default(),
            known_seen: Default::default(),
        };
        let doc = member::not_yet_arrived(&record);
        let data_dir = dir.clone();
        let files = tokio::task::spawn_blocking(move || data_dir.join_map(&record))
            .await
            .expect("joining a map panicked")?;
        let member = self.register(doc, files, dir).await;
        Ok(Joined {
            member: member.ok_or(JoinError::ShutDown)?,
            outcome: JoinOutcome::NewMap,
        })
    }

    /// Starts a new map's member and network and adds it to the running
    /// maps. `None` if the installation shut down meanwhile; the map is on
    /// disk and starts with the next open.
    async fn register(
        &self,
        doc: MapDocument,
        files: MapFiles,
        dir: Arc<DataDir>,
    ) -> Option<Member> {
        let running = start(
            doc,
            files,
            &dir,
            &self.transport,
            &self.gate,
            &self.own_kills,
        );
        drop(dir);
        let member = running.member.clone();
        let shut_down = {
            let mut state = self.lock();
            if state.data_dir.is_some() {
                member.take_own_kills();
                state.members.insert(member.map_id(), running);
                None
            } else {
                Some(running)
            }
        };
        if let Some(mut running) = shut_down {
            running.stop_network(goodbye_deadline()).await;
            running.member.stop().await;
            let _ = running.task.await;
            return None;
        }
        Some(member)
    }

    /// Leaves the map `map_id`: stops its member (later calls on it fail with
    /// [`MemberError::Stopped`]), takes its onion service down, asks the
    /// transport to forget it, and deletes `maps/<map_id>/` with everything
    /// in it.
    ///
    /// First it takes this member's characters off the roster (ADR 0017),
    /// waiting at most [`LEAVE_ROSTER_TIMEOUT`] for the connected peers to
    /// get that. Nothing else is announced to the other members; they find
    /// this member unreachable. With no peer connected, its characters stay
    /// on their roster.
    pub async fn leave(&self, map_id: MapId) -> Result<(), LeaveError> {
        let mut running = {
            let mut state = self.lock();
            if state.data_dir.is_none() {
                return Err(LeaveError::ShutDown);
            }
            state
                .members
                .remove(&map_id)
                .ok_or(LeaveError::UnknownMap)?
        };
        // Stopped first, so it can't add the characters again.
        running.roster.abort();
        let _ = (&mut running.roster).await;
        let deadline = tokio::time::Instant::now() + LEAVE_ROSTER_TIMEOUT;
        running.member.leave_roster(deadline).await;
        running.stop_network(goodbye_deadline()).await;
        let files = running.member.leave().await;
        let _ = (&mut running.task).await;
        self.transport
            .forget(map_id, &running.nickname)
            .await
            .map_err(LeaveError::Transport)?;
        let Some(files) = files else {
            // The actor had already stopped (it can't without shutdown).
            return Err(LeaveError::ShutDown);
        };
        tokio::task::spawn_blocking(move || files.remove())
            .await
            .expect("deleting a map panicked")?;
        Ok(())
    }

    /// Compacts every map and stops its actor and network, waiting at most
    /// [`SHUTDOWN_TIMEOUT`]. Edits already sent are finished first, and so is
    /// a change to the settings or characters that is being written; later
    /// calls on any [`Member`] fail with [`MemberError::Stopped`].
    ///
    /// Releases the data directory's `LOCK` once every actor has stopped and
    /// that change is written.
    /// Calling it again does nothing.
    pub async fn shutdown(&self) -> Result<(), ShutdownError> {
        let (mut members, dir) = {
            let mut state = self.lock();
            if let Some(dir) = &state.data_dir {
                state.record_at_shutdown = dir.installation();
            }
            (std::mem::take(&mut state.members), state.data_dir.take())
        };

        let deadline = tokio::time::Instant::now() + SHUTDOWN_TIMEOUT;
        for running in members.values() {
            running.begin_stop_network();
        }
        let goodbye = goodbye_deadline().min(deadline);
        for running in members.values_mut() {
            running.stop_network(goodbye).await;
            let _ = tokio::time::timeout_at(deadline, running.member.stop()).await;
        }
        if let Some(dir) = dir {
            // A change that changes nothing comes after the one being written.
            let last = tokio::task::spawn_blocking(move || dir.update_installation(|r| r.clone()));
            if let Ok(Ok(Ok(record))) = tokio::time::timeout_at(deadline, last).await {
                self.lock().record_at_shutdown = record;
            }
        }
        let mut unfinished = Vec::new();
        for (map_id, running) in members {
            let abort = running.task.abort_handle();
            match tokio::time::timeout_at(deadline, running.task).await {
                Ok(Ok(Ok(()))) => {}
                Ok(_) => unfinished.push(map_id),
                Err(_) => {
                    abort.abort();
                    unfinished.push(map_id);
                }
            }
        }
        if unfinished.is_empty() {
            Ok(())
        } else {
            Err(ShutdownError { unfinished })
        }
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// Starts a map's actor, its network task and its roster task.
fn start(
    doc: MapDocument,
    files: MapFiles,
    dir: &Arc<DataDir>,
    transport: &Arc<dyn Transport>,
    gate: &Arc<dyn GateServices>,
    own_kills: &Arc<Mutex<OwnKills>>,
) -> Running {
    let record = files.record();
    let nickname = record.onion_nickname.clone();
    let map_id = record.map_id;
    let secret = polarized_net::MapSecret(record.secret.0);
    let heard_of = heard_of::HeardOf::load(record, now());
    let (member, invited, task) = member::spawn(doc, files, gate, own_kills.clone());
    let (closing, closing_rx) = tokio::sync::watch::channel(false);
    // Not waited for: they hold nothing but the member's handle.
    tokio::spawn(switching::keep_admitted(member.clone(), closing_rx.clone()));
    tokio::spawn(homes::keep_homes_signed(member.clone(), closing_rx.clone()));
    let roster = roster::keep_roster(member.clone(), Arc::downgrade(dir), closing_rx.clone());
    let roster = tokio::spawn(roster);
    let network = network::Network {
        map_id,
        nickname: nickname.clone(),
        secret,
        gate: member.gate(),
        transport: transport.clone(),
        member: member.clone(),
        heard_of,
        invited,
        closing: closing_rx,
    };
    let network = tokio::spawn(network.run());
    Running {
        member,
        task,
        network,
        roster,
        closing,
        nickname,
    }
}

/// Loads a map's snapshot and applies every change file left after it. A
/// joined map whose document hasn't arrived gets an empty one.
fn load_document(files: &MapFiles) -> Result<MapDocument, OpenError> {
    let record = files.record();
    let corrupt = |error| OpenError::CorruptMap {
        map_id: record.map_id,
        error,
    };
    let (Some(epoch), Some(stored)) = (record.epoch, files.load()?) else {
        return Ok(member::not_yet_arrived(record));
    };
    let id = DocumentId {
        map_id: record.map_id,
        epoch,
    };
    let mut doc =
        MapDocument::load(id, record.actor_id.clone(), &stored.snapshot).map_err(corrupt)?;
    for change in &stored.changes {
        doc.load_incremental(change).map_err(corrupt)?;
    }
    // Everything loaded is already on disk; start counting new changes here.
    let _ = doc.save_incremental();
    Ok(doc)
}

/// The current time, as the map stores it.
pub(crate) fn now() -> Timestamp {
    timestamp(SystemTime::now())
}

/// `at`, as the map stores it.
fn timestamp(at: SystemTime) -> Timestamp {
    let millis = at.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis());
    Timestamp(i64::try_from(millis).unwrap_or(i64::MAX))
}

fn random<const N: usize>() -> [u8; N] {
    let mut bytes = [0; N];
    getrandom::fill(&mut bytes).expect("the OS random number source failed");
    bytes
}

/// A random number below `n`, which isn't 0.
fn random_below(n: usize) -> usize {
    let below = u64::from_le_bytes(random()) % n as u64;
    usize::try_from(below).expect("below a usize")
}

/// A random Arti nickname (`[a-z0-9-]`), unrelated to anything else so it
/// can't link one installation's maps.
fn onion_nickname() -> String {
    let hex: String = random::<10>().iter().map(|b| format!("{b:02x}")).collect();
    format!("pz-{hex}")
}

/// Error returned by [`Installation::open`].
#[derive(Debug)]
pub enum OpenError {
    /// Another installation, in this process or another, has the data
    /// directory open.
    Locked,
    /// The data was written by a newer version of Polarized.
    NewerFormat {
        found: u32,
        supported: u32,
    },
    Store(StoreError),
    /// A map's saved document can't be loaded.
    CorruptMap {
        map_id: MapId,
        error: LoadError,
    },
}

impl From<polarized_store::OpenError> for OpenError {
    fn from(e: polarized_store::OpenError) -> Self {
        match e {
            polarized_store::OpenError::Locked => Self::Locked,
            polarized_store::OpenError::NewerFormat { found, supported } => {
                Self::NewerFormat { found, supported }
            }
            polarized_store::OpenError::Store(e) => Self::Store(e),
        }
    }
}

impl From<StoreError> for OpenError {
    fn from(e: StoreError) -> Self {
        Self::Store(e)
    }
}

impl fmt::Display for OpenError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Locked => f.write_str("the data directory is in use by another Polarized"),
            Self::NewerFormat { found, supported } => write!(
                f,
                "the data directory has format {found}, newer than the {supported} this version understands"
            ),
            Self::Store(e) => e.fmt(f),
            Self::CorruptMap { map_id, error } => {
                write!(f, "map {map_id} can't be loaded: {error}")
            }
        }
    }
}

impl std::error::Error for OpenError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Store(e) => Some(e),
            Self::CorruptMap { error, .. } => Some(error),
            _ => None,
        }
    }
}

/// Error returned by [`Installation::create_map`].
#[derive(Debug)]
pub enum CreateMapError {
    /// The installation has been shut down.
    ShutDown,
    Store(StoreError),
    /// A gated map can't have more than `max` characters switched on
    /// ([`MAX_GATE_CHARACTERS`]). Nothing was written.
    TooManyCharacters {
        max: usize,
    },
}

impl From<StoreError> for CreateMapError {
    fn from(e: StoreError) -> Self {
        Self::Store(e)
    }
}

impl fmt::Display for CreateMapError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ShutDown => f.write_str("the installation has been shut down"),
            Self::Store(e) => write!(f, "the map couldn't be written: {e}"),
            Self::TooManyCharacters { max } => too_many_characters(f, *max),
        }
    }
}

impl std::error::Error for CreateMapError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Store(e) => Some(e),
            Self::ShutDown | Self::TooManyCharacters { .. } => None,
        }
    }
}

/// Error returned by [`Installation::update_settings`] and
/// [`Installation::update_characters`].
#[derive(Debug)]
pub enum SettingsError {
    /// The installation has been shut down.
    ShutDown,
    Store(StoreError),
}

impl From<StoreError> for SettingsError {
    fn from(e: StoreError) -> Self {
        Self::Store(e)
    }
}

impl fmt::Display for SettingsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ShutDown => f.write_str("the installation has been shut down"),
            Self::Store(e) => write!(f, "installation.json couldn't be written: {e}"),
        }
    }
}

impl std::error::Error for SettingsError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Store(e) => Some(e),
            Self::ShutDown => None,
        }
    }
}

/// Error returned by a [`Member`] call.
#[derive(Debug)]
pub enum MemberError {
    /// The member's actor has stopped (the installation was shut down).
    Stopped,
    /// The edit doesn't apply to the map. Nothing was written.
    Edit(EditError),
    Read(ReadError),
    /// The change couldn't be written to disk. It is in memory and is saved
    /// with the next successful write or compaction.
    Store(StoreError),
    /// In a map with an owner key, this member can't change the homes.
    /// Nothing was written.
    Homes(HomesRefused),
    /// In a map with an owner key, this member can't rename the map: it is
    /// neither the owner nor a manager. Nothing was written.
    RenameNotPermitted,
    /// This member can't change the map-wide destinations like that.
    /// Nothing was written.
    MapDestinations(MapDestinationsRefused),
}

fn too_many_characters(f: &mut fmt::Formatter<'_>, max: usize) -> fmt::Result {
    write!(
        f,
        "a gated map can have at most {max} characters switched on; switch one off first"
    )
}

impl fmt::Display for MemberError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Stopped => f.write_str("the map has stopped"),
            Self::Edit(e) => e.fmt(f),
            Self::Read(e) => e.fmt(f),
            Self::Store(e) => write!(f, "the change couldn't be saved: {e}"),
            Self::Homes(e) => e.fmt(f),
            Self::MapDestinations(e) => e.fmt(f),
            Self::RenameNotPermitted => {
                f.write_str("only the map's owner or a manager can rename it")
            }
        }
    }
}

impl std::error::Error for MemberError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Edit(e) => Some(e),
            Self::Read(e) => Some(e),
            Self::Store(e) => Some(e),
            Self::Homes(e) => Some(e),
            Self::MapDestinations(e) => Some(e),
            Self::Stopped | Self::RenameNotPermitted => None,
        }
    }
}

/// Error returned by [`Installation::shutdown`] when some maps didn't stop
/// cleanly in time. Their change files are still on disk and are applied on
/// the next open, so no persisted edit is lost.
#[derive(Debug)]
pub struct ShutdownError {
    pub unfinished: Vec<MapId>,
}

impl fmt::Display for ShutdownError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} map(s) didn't shut down cleanly",
            self.unfinished.len()
        )
    }
}

impl std::error::Error for ShutdownError {}

/// What [`Installation::join`] did.
#[derive(Debug)]
pub struct Joined {
    /// This installation's member of the map the invite is for.
    pub member: Member,
    pub outcome: JoinOutcome,
}

/// Whether [`Installation::join`] joined a map.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JoinOutcome {
    /// It did.
    NewMap,
    /// This installation was in the map already. This many of the invite's
    /// addresses weren't known peers yet, and are now.
    AddedAddresses(usize),
}

/// Error returned by [`Installation::join`].
#[derive(Debug)]
pub enum JoinError {
    /// This installation is in the map with the invite's ID, but the invite
    /// has another secret, access policy or owner key. Nothing was written.
    Mismatch,
    /// The installation has been shut down.
    ShutDown,
    /// In a gated map, `character_id` can't be switched on
    /// ([`check_to_join`]). Nothing was written.
    Refused {
        character_id: u64,
        why: SwitchError,
    },
    Store(StoreError),
}

impl From<StoreError> for JoinError {
    fn from(e: StoreError) -> Self {
        Self::Store(e)
    }
}

impl fmt::Display for JoinError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Mismatch => f.write_str(
                "the invite doesn't match the map you're in: it has the same ID, but another \
                 secret, access policy or owner key",
            ),
            Self::ShutDown => f.write_str("the installation has been shut down"),
            Self::Refused { character_id, why } => {
                write!(f, "character {character_id} can't be switched on: {why}")
            }
            Self::Store(e) => write!(f, "the map couldn't be written: {e}"),
        }
    }
}

impl std::error::Error for JoinError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Store(e) => Some(e),
            Self::Refused { why, .. } => Some(why),
            _ => None,
        }
    }
}

/// Error returned by [`Installation::leave`].
#[derive(Debug)]
pub enum LeaveError {
    /// This installation isn't in the map.
    UnknownMap,
    /// The installation has been shut down.
    ShutDown,
    /// The transport couldn't forget the map's onion service. The map has
    /// stopped but its directory is still there.
    Transport(std::io::Error),
    /// The map's directory couldn't be deleted.
    Store(StoreError),
}

impl From<StoreError> for LeaveError {
    fn from(e: StoreError) -> Self {
        Self::Store(e)
    }
}

impl fmt::Display for LeaveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownMap => f.write_str("you aren't in this map"),
            Self::ShutDown => f.write_str("the installation has been shut down"),
            Self::Transport(e) => write!(f, "the map's onion service couldn't be removed: {e}"),
            Self::Store(e) => write!(f, "the map's files couldn't be deleted: {e}"),
        }
    }
}

impl std::error::Error for LeaveError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Transport(e) => Some(e),
            Self::Store(e) => Some(e),
            _ => None,
        }
    }
}
