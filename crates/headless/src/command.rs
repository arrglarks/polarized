//! The subcommands that act on the installation: `join`, `leave`, `list`,
//! `invite`, `switch`, `characters` and `logout`, and adding a character
//! `login` logged in. The same code answers them inside `run` (over the
//! control socket) and in a short-lived installation when nothing runs.

use std::fmt::Write as _;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use polarized_runtime::{
    AccessPolicy, AffiliationLookup, Character, Epoch, Installation, Invite, LookupUnreachable,
    MapId, Member, MemberError, OnionAddr, PeerState, PeerStatus, Timestamp, Verdict,
};

use serde::{Deserialize, Serialize};

use crate::error::{CommandError, ErrorKind};
use crate::gate::Gate;

/// How long `invite` waits for the map's onion address.
const INVITE_TIMEOUT: Duration = Duration::from_secs(30);

/// What `join` says to a gated invite without `--character`.
pub const NEEDS_CHARACTER: &str = "this invite is for a gated map: give the gate character to \
    switch on for it with --character <name or ID> (log one in first with \
    `polarized-headless login`)";

/// Why the always-on member never switches a character on for an ungated
/// map, as `join` and `switch` say it.
const NO_CHARACTER_ON_UNGATED: &str =
    "the always-on member switches no character on for an ungated map";

/// What a map not arrived from a peer yet is listed as, in place of its
/// name.
const NOT_ARRIVED: &str = "(not arrived yet)";

/// A subcommand for the installation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Request {
    /// Join the map an invite is for, with a gate character for a gated
    /// map (by name or ID).
    Join {
        invite: String,
        character: Option<String>,
    },
    /// Leave a map, by ID or unique name.
    Leave(String),
    /// Every map, with its epoch, peers and last sync.
    List,
    /// An invite to a map, by ID or unique name.
    Invite(String),
    /// Switch a gate character on or off for a gated map.
    Switch {
        map: String,
        character: String,
        on: bool,
    },
    /// The characters logged in, and the maps each is switched on in.
    Characters,
    /// Log a character out: delete its gate login and switch it off
    /// everywhere.
    Logout(String),
    /// Add a character `login` just logged in (its gate login is already
    /// in the token file).
    AddCharacter { id: u64, name: String },
}

/// Parses `text` as an invite and checks `--character` goes with it: one
/// for a gated map, none for an ungated one. The check `join` makes before
/// anything is written.
pub fn check_join(text: &str, character: Option<&str>) -> Result<Invite, CommandError> {
    let invite: Invite = text
        .trim()
        .parse()
        .map_err(|e| invalid(format!("that isn't a valid invite: {e}")))?;
    match (invite.policy().is_some(), character.is_some()) {
        (true, false) => Err(invalid(NEEDS_CHARACTER)),
        (false, true) => Err(invalid(format!(
            "this invite is for an ungated map, and {NO_CHARACTER_ON_UNGATED}; leave out \
             --character"
        ))),
        _ => Ok(invite),
    }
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
    gate: &Gate,
    request: &Request,
    mode: Mode,
    joined: impl FnOnce(&Member),
) -> Result<String, CommandError> {
    match request {
        Request::Join { invite, character } => {
            let invite = check_join(invite, character.as_deref())?;
            let name = invite.name().clone();
            let switched_on = match (character, invite.policy()) {
                (Some(query), Some(policy)) => {
                    let known = installation.characters();
                    vec![check_join_character(&known, gate, policy, query).await?]
                }
                _ => Vec::new(),
            };
            let ids: Vec<u64> = switched_on.iter().map(|c| c.id).collect();
            let member = installation
                .join_switched_on(invite, &ids)
                .await
                .map_err(|e| CommandError::new(ErrorKind::Map, format!("couldn't join: {e}")))?;
            joined(&member);
            let mut out = format!("joined {} ({name})\n", member.map_id());
            for character in switched_on {
                let _ = writeln!(out, "{} is switched on for it", label(&character));
            }
            Ok(out)
        }
        Request::Leave(map) => {
            let member = find(installation, map).await?;
            installation
                .leave(member.map_id())
                .await
                .map_err(|e| CommandError::new(ErrorKind::Map, format!("couldn't leave: {e}")))?;
            Ok(format!("left {}\n", member.map_id()))
        }
        Request::List => Ok(list(installation, mode).await),
        Request::Invite(map) => {
            let member = find(installation, map).await?;
            let invite = tokio::time::timeout(INVITE_TIMEOUT, member.invite())
                .await
                .map_err(|_| {
                    CommandError::new(
                        ErrorKind::Network,
                        "the map's onion service didn't come up in time",
                    )
                })?
                .map_err(|e| match e {
                    MemberError::Read(_) => CommandError::new(
                        ErrorKind::NotArrived,
                        "this map hasn't arrived from a peer yet, so there is nothing to invite to",
                    ),
                    e => CommandError::new(ErrorKind::Map, format!("couldn't make an invite: {e}")),
                })?;
            Ok(format!("{invite}\n"))
        }
        Request::Switch { map, character, on } => {
            switch(installation, gate, map, character, *on).await
        }
        Request::Characters => characters(installation, gate).await,
        Request::Logout(query) => {
            let character = find_character(&installation.characters(), query)?;
            let mut off = Vec::new();
            for member in installation.members() {
                if member.is_switched_on(character.id) {
                    member.set_switch(character.id, false).await.map_err(|e| {
                        CommandError::new(ErrorKind::Map, format!("couldn't switch it off: {e}"))
                    })?;
                    off.push(member.map_id());
                }
            }
            gate.characters
                .logout(character.id)
                .await
                .map_err(|e| storage(format!("couldn't delete its gate login: {e}")))?;
            let id = character.id;
            installation
                .update_characters(move |list| list.retain(|c| c.id != id))
                .await
                .map_err(|e| storage(format!("couldn't save the characters: {e}")))?;
            let mut out = format!("logged out {}\n", label(&character));
            for map in off {
                let _ = writeln!(out, "switched off in {map}");
            }
            Ok(out)
        }
        Request::AddCharacter { id, name } => {
            let (id, name) = (*id, name.clone());
            gate.characters.add_known(id, name.clone());
            let saved = name.clone();
            installation
                .update_characters(move |list| match list.iter_mut().find(|c| c.id == id) {
                    Some(known) => known.name = saved,
                    None => list.push(Character { id, name: saved }),
                })
                .await
                .map_err(|e| storage(format!("couldn't save the character: {e}")))?;
            Ok(format!(
                "logged in {name} ({id}) with a gate login; switch it on for a gated map with \
                 `polarized-headless join <invite> --character {id}` or `polarized-headless switch`\n"
            ))
        }
    }
}

/// Switches `character` on or off for the gated map `map`, refusing what
/// the app refuses: one off the map's ACL, outside its access policy (or
/// that can't be checked), or with no gate login on the box.
async fn switch(
    installation: &Installation,
    gate: &Gate,
    map: &str,
    character: &str,
    on: bool,
) -> Result<String, CommandError> {
    let member = find(installation, map).await?;
    let map_id = member.map_id();
    if member.policy().is_none() {
        return Err(invalid(format!(
            "{map_id} is an ungated map, and {NO_CHARACTER_ON_UNGATED}"
        )));
    }
    let character = find_character(&installation.characters(), character)?;
    let who = label(&character);
    if on == member.is_switched_on(character.id) {
        let state = if on { "on" } else { "off" };
        return Ok(format!("{who} is already switched {state} for {map_id}\n"));
    }
    if on {
        if !member.admits(character.id) {
            return Err(CommandError::new(
                ErrorKind::NotAdmitted,
                format!("{who} is {}", MemberError::NotOnAcl),
            ));
        }
        let lookup = gate.affiliations();
        let checked = member
            .check_affiliations(&lookup, &[character.id], SystemTime::now())
            .await
            .map_err(|e| storage(format!("couldn't check {who}: {e}")))?;
        let verdict = checked
            .and_then(|c| c.get(&character.id).map(|c| c.verdict))
            .unwrap_or(Verdict::Unverifiable);
        refuse_unless_passing(&character, verdict)?;
        if !has_gate_login(gate, &character).await? {
            return Err(no_gate_login(&character));
        }
    }
    member
        .set_switch(character.id, on)
        .await
        .map_err(|e| CommandError::new(ErrorKind::Map, format!("couldn't switch {who}: {e}")))?;
    if on {
        Ok(format!("{who} is switched on for {map_id}\n"))
    } else if member.switched_on().is_empty() {
        Ok(format!(
            "{who} is switched off for {map_id}; with no character on, this member is \
             disconnected from it until one is switched on again\n"
        ))
    } else {
        Ok(format!("{who} is switched off for {map_id}\n"))
    }
}

/// `characters`: each character, whether its gate login is here, and the
/// maps it is switched on in.
async fn characters(installation: &Installation, gate: &Gate) -> Result<String, CommandError> {
    let characters = installation.characters();
    if characters.is_empty() {
        return Ok(
            "no characters: log a gate character in with `polarized-headless login`\n".to_owned(),
        );
    }
    let members = installation.members();
    let mut out = String::new();
    for character in characters {
        let login = if has_gate_login(gate, &character).await? {
            "gate login"
        } else {
            "no gate login: log it in again"
        };
        let _ = writeln!(out, "{}  {login}", label(&character));
        let mut on = 0;
        for member in members.iter().filter(|m| m.is_switched_on(character.id)) {
            on += 1;
            let name = name(member).await.unwrap_or_else(|| NOT_ARRIVED.to_owned());
            let _ = writeln!(out, "  on in {}  {name}", member.map_id());
        }
        if on == 0 {
            out.push_str("  switched on in no map\n");
        }
    }
    Ok(out)
}

/// The checks `join --character` makes before anything is written: the
/// character `query` names among those `known` here, with a gate login on
/// this box, passing the invite's access `policy` (or refused as
/// unverifiable while ESI can't be reached), each refused with the words
/// `switch` uses.
///
/// The map's ACL isn't checked: it arrives with the map, after the first
/// sync, so its peers check it. A character it doesn't list is refused by
/// them, and switched off here once the ACL arrives.
pub async fn check_join_character(
    known: &[Character],
    gate: &Gate,
    policy: &AccessPolicy,
    query: &str,
) -> Result<Character, CommandError> {
    let character = find_character(known, query)?;
    if !has_gate_login(gate, &character).await? {
        return Err(no_gate_login(&character));
    }
    let verdict = match gate
        .affiliations()
        .look_up(&[character.id], SystemTime::now())
        .await
    {
        Err(LookupUnreachable) => Verdict::Unverifiable,
        Ok(answer) => match answer.found.iter().find(|a| a.character_id == character.id) {
            Some(a) if policy.passes(a.corporation_id, a.alliance_id) => Verdict::Passes,
            // Elsewhere, or an ID ESI calls invalid.
            _ => Verdict::NotAllowed,
        },
    };
    refuse_unless_passing(&character, verdict)?;
    Ok(character)
}

/// Refuses switching `character` on for a gated map unless `verdict` says
/// it passes.
fn refuse_unless_passing(character: &Character, verdict: Verdict) -> Result<(), CommandError> {
    let who = label(character);
    let (kind, message) = match verdict {
        Verdict::Passes => return Ok(()),
        Verdict::NotAllowed => (
            ErrorKind::NotAllowed,
            format!("{who} isn't in a corporation or alliance this map's access policy allows"),
        ),
        Verdict::NotAdmitted => (
            ErrorKind::NotAdmitted,
            format!("{who} is {}", MemberError::NotOnAcl),
        ),
        Verdict::Unverifiable => (
            ErrorKind::EsiUnreachable,
            format!(
                "{who} couldn't be checked against this map's access policy, as ESI can't be \
                 reached; try again later"
            ),
        ),
    };
    Err(CommandError::new(kind, message))
}

/// The character `query` names among `characters`: its ID, or its name
/// (ignoring case).
fn find_character(characters: &[Character], query: &str) -> Result<Character, CommandError> {
    let query = query.trim();
    if let Ok(id) = query.parse::<u64>()
        && let Some(character) = characters.iter().find(|c| c.id == id)
    {
        return Ok(character.clone());
    }
    let mut named: Vec<Character> = characters
        .iter()
        .filter(|c| c.name.eq_ignore_ascii_case(query))
        .cloned()
        .collect();
    match named.len() {
        0 => Err(CommandError::new(
            ErrorKind::UnknownCharacter,
            format!(
                "no character {query:?} is logged in here; log it in with `polarized-headless login`"
            ),
        )),
        1 => Ok(named.remove(0)),
        _ => Err(invalid(format!(
            "several characters are named {query:?}; give its ID"
        ))),
    }
}

async fn has_gate_login(gate: &Gate, character: &Character) -> Result<bool, CommandError> {
    gate.characters
        .has_gate_login(character.id)
        .await
        .map_err(|e| storage(format!("couldn't read the gate logins: {e}")))
}

fn no_gate_login(character: &Character) -> CommandError {
    CommandError::new(
        ErrorKind::NoGateLogin,
        format!(
            "{} has no gate login on this box; log it in with `polarized-headless login`",
            label(character)
        ),
    )
}

fn invalid(message: impl std::fmt::Display) -> CommandError {
    CommandError::new(ErrorKind::InvalidArgument, message)
}

fn storage(message: impl std::fmt::Display) -> CommandError {
    CommandError::new(ErrorKind::Storage, message)
}

/// A character as `Name (ID)`.
fn label(character: &Character) -> String {
    format!("{} ({})", character.name, character.id)
}

/// The map `query` names: its ID, or a name only one map has.
async fn find(installation: &Installation, query: &str) -> Result<Member, CommandError> {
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
        0 => Err(CommandError::new(
            ErrorKind::UnknownMap,
            format!("no map has the ID or name {query:?}"),
        )),
        1 => Ok(named.remove(0)),
        n => {
            let ids: Vec<String> = named.iter().map(|m| m.map_id().to_string()).collect();
            Err(invalid(format!(
                "{n} maps are named {query:?}; give one of their IDs: {}",
                ids.join(", ")
            )))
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
            .unwrap_or_else(|| NOT_ARRIVED.to_owned());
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
