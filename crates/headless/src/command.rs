//! The subcommands that act on the installation: `join`, `leave`, `list`
//! and `invite`. The same code answers them inside `run` (over the control
//! socket) and in a short-lived installation when nothing runs.

use std::fmt::Write as _;
use std::time::{Duration, UNIX_EPOCH};

use polarized_runtime::{
    Epoch, Installation, Invite, MapId, Member, MemberError, OnionAddr, PeerState, PeerStatus,
    Timestamp,
};

/// How long `invite` waits for the map's onion address.
const INVITE_TIMEOUT: Duration = Duration::from_secs(30);

/// What `join` says to a gated invite (#420; #421 lifts this).
pub const GATED_REFUSAL: &str =
    "this invite is for a gated map, and gated maps aren't supported yet by polarized-headless";

/// A subcommand for the installation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Request {
    /// Join the map an invite is for.
    Join(String),
    /// Leave a map, by ID or unique name.
    Leave(String),
    /// Every map, with its epoch, peers and last sync.
    List,
    /// An invite to a map, by ID or unique name.
    Invite(String),
}

/// Parses `text` as an invite to an ungated map: the check `join` makes
/// before anything is written.
pub fn ungated_invite(text: &str) -> Result<Invite, String> {
    let invite: Invite = text
        .trim()
        .parse()
        .map_err(|e| format!("that isn't a valid invite: {e}"))?;
    if invite.policy().is_some() {
        return Err(GATED_REFUSAL.to_owned());
    }
    Ok(invite)
}

/// How a request runs: inside `run`, which knows each peer's state, or in a
/// short-lived installation, which doesn't.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Live,
    Stopped,
}

/// Carries out `request` on `installation`: the text to print on success,
/// or the message to show on failure. A map joined here is passed to
/// `joined`, for `run` to log its status.
pub async fn execute(
    installation: &Installation,
    request: &Request,
    mode: Mode,
    joined: impl FnOnce(&Member),
) -> Result<String, String> {
    match request {
        Request::Join(text) => {
            let invite = ungated_invite(text)?;
            let name = invite.name().clone();
            let member = installation
                .join(invite)
                .await
                .map_err(|e| format!("couldn't join: {e}"))?;
            joined(&member);
            Ok(format!("joined {} ({name})\n", member.map_id()))
        }
        Request::Leave(map) => {
            let member = find(installation, map).await?;
            installation
                .leave(member.map_id())
                .await
                .map_err(|e| format!("couldn't leave: {e}"))?;
            Ok(format!("left {}\n", member.map_id()))
        }
        Request::List => Ok(list(installation, mode).await),
        Request::Invite(map) => {
            let member = find(installation, map).await?;
            let invite = tokio::time::timeout(INVITE_TIMEOUT, member.invite())
                .await
                .map_err(|_| "the map's onion service didn't come up in time".to_owned())?
                .map_err(|e| match e {
                    MemberError::Read(_) => {
                        "this map hasn't arrived from a peer yet, so there is nothing to invite to"
                            .to_owned()
                    }
                    e => format!("couldn't make an invite: {e}"),
                })?;
            Ok(format!("{invite}\n"))
        }
    }
}

/// The map `query` names: its ID, or a name only one map has.
async fn find(installation: &Installation, query: &str) -> Result<Member, String> {
    let query = query.trim();
    if let Ok(id) = query.parse::<MapId>()
        && let Some(member) = installation.member(id)
    {
        return Ok(member);
    }
    let mut named = Vec::new();
    for member in installation.members() {
        if name(&member).await.as_deref() == Some(query) {
            named.push(member);
        }
    }
    match named.len() {
        0 => Err(format!("no map has the ID or name {query:?}")),
        1 => Ok(named.remove(0)),
        n => {
            let ids: Vec<String> = named.iter().map(|m| m.map_id().to_string()).collect();
            Err(format!(
                "{n} maps are named {query:?}; give one of their IDs: {}",
                ids.join(", ")
            ))
        }
    }
}

/// The map's name; `None` until a joined map has arrived.
async fn name(member: &Member) -> Option<String> {
    let state = member.state().await.ok()?;
    Some(state.meta.name.to_string())
}

async fn list(installation: &Installation, mode: Mode) -> String {
    let members = installation.members();
    if members.is_empty() {
        return "no maps: join one with `polarized-headless join <invite>`\n".to_owned();
    }
    let mut out = String::new();
    if mode == Mode::Stopped {
        out.push_str(
            "polarized-headless isn't running here: peers' states and syncs are only known while it runs\n\n",
        );
    }
    for member in members {
        let name = name(&member)
            .await
            .unwrap_or_else(|| "(not arrived yet)".to_owned());
        let _ = writeln!(out, "{}  {name}", member.map_id());
        let epoch = member.epoch().map_or("none yet".to_owned(), epoch_text);
        let _ = writeln!(out, "  epoch {epoch}");
        let peers = member.peers();
        if mode == Mode::Live {
            let last = peers.values().filter_map(|p| p.synced_at).max();
            let _ = writeln!(out, "  last sync {}", last.map_or("never".to_owned(), time));
        }
        let mut known = member.known_peers();
        known.extend(
            peers
                .keys()
                .filter(|p| !known.contains(p))
                .cloned()
                .collect::<Vec<_>>(),
        );
        if known.is_empty() {
            out.push_str("  no peers\n");
        }
        for peer in known {
            let _ = writeln!(out, "  peer {}", peer_line(&peer, peers.get(&peer), mode));
        }
    }
    out
}

fn peer_line(peer: &OnionAddr, status: Option<&PeerStatus>, mode: Mode) -> String {
    let Some(status) = status.filter(|_| mode == Mode::Live) else {
        return match mode {
            Mode::Live => format!("{peer}  not dialed yet"),
            Mode::Stopped => format!("{peer}"),
        };
    };
    let synced = status.synced_at.map_or("never synced".to_owned(), |at| {
        format!("synced {}", time(at))
    });
    format!("{peer}  {}, {synced}", state_text(&status.state))
}

/// A peer's state in words, for `list` and the log.
pub fn state_text(state: &PeerState) -> String {
    match state {
        PeerState::Connecting => "connecting".to_owned(),
        PeerState::Connected => "connected".to_owned(),
        PeerState::Unreachable { since } => format!("unreachable since {}", time(*since)),
        PeerState::Refused(reason) => format!("refused: {reason}"),
        other => format!("{other:?}"),
    }
}

/// An epoch as its sequence number and ID, as in the data directory.
pub fn epoch_text(epoch: Epoch) -> String {
    let id: String = epoch.id.iter().map(|b| format!("{b:02x}")).collect();
    format!("{} ({id})", epoch.seq)
}

/// A map timestamp in RFC 3339, UTC.
pub fn time(at: Timestamp) -> String {
    // humantime only formats years up to 9999.
    const LAST: u64 = 253_402_300_799_000;
    let millis = u64::try_from(at.0).unwrap_or(0).min(LAST);
    humantime::format_rfc3339_seconds(UNIX_EPOCH + Duration::from_millis(millis)).to_string()
}
