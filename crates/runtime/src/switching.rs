//! The one rule for switching a gate character on and off (ADR 0014, ADR
//! 0018): the app and headless only word its outcome.
//!
//! A character may be switched on for a gated map when it is on the map's
//! ACL (tested first, without asking ESI), then passes the access policy,
//! then has a login that gives gate tokens ([`Member::set_switch`]). Joining needs the same
//! ([`check_to_join`]) but for the ACL, which arrives with the first sync.
//!
//! A character that stops passing is switched off here, not by whoever
//! follows the status stream: one a new ACL leaves out by
//! [`keep_admitted`], one outside the policy by the map's re-check, which
//! also tries again what [`keep_admitted`] couldn't save. Either is
//! reported as [`Status::CharacterSwitchedOff`].

use std::collections::BTreeMap;
use std::fmt;
use std::time::SystemTime;

use polarized_core::AccessPolicy;
use polarized_net::MAX_GATE_CHARACTERS;
use tokio::sync::watch;

use crate::affiliation::{AffiliationLookup, CharacterAffiliation, LookedUp, Verdict};
use crate::gate::{GateLoginsUnreadable, GateServices, MapGate};
use crate::member::{Member, Status};
use crate::{MemberError, too_many_characters};

/// Why a character couldn't be switched on (or, for
/// [`Member`](Self::Member), on or off). Nothing changed.
#[derive(Debug)]
pub enum SwitchError {
    /// The gated map's ACL is on and doesn't list it (ADR 0018).
    NotOnAcl,
    /// It is outside the map's access policy, or ESI calls it invalid.
    NotAllowed,
    /// It couldn't be checked: ESI couldn't be reached, or left it out of
    /// its answer, and no recent check applies.
    Unverifiable,
    /// The map's affiliation cache couldn't be read or saved, so it wasn't
    /// checked.
    Unchecked(MemberError),
    /// It has no login that gives gate tokens to show peers.
    NoGateLogin,
    /// Whether it has such a login couldn't be read.
    GateLoginsUnreadable(GateLoginsUnreadable),
    /// The gated map already has `max` characters switched on
    /// ([`MAX_GATE_CHARACTERS`]).
    TooManyCharacters { max: usize },
    /// The switch couldn't be saved.
    Member(MemberError),
}

impl fmt::Display for SwitchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotOnAcl => f.write_str("not on this map's ACL; ask a manager to add it"),
            Self::NotAllowed => {
                f.write_str("not in a corporation or alliance this map's access policy allows")
            }
            Self::Unverifiable => {
                f.write_str("it couldn't be checked against this map's access policy")
            }
            Self::Unchecked(e) | Self::Member(e) => e.fmt(f),
            Self::NoGateLogin => f.write_str("it has no login that can prove it to peers"),
            Self::GateLoginsUnreadable(e) => e.fmt(f),
            Self::TooManyCharacters { max } => too_many_characters(f, *max),
        }
    }
}

impl std::error::Error for SwitchError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Unchecked(e) | Self::Member(e) => Some(e),
            Self::GateLoginsUnreadable(e) => Some(e),
            _ => None,
        }
    }
}

impl From<MemberError> for SwitchError {
    fn from(e: MemberError) -> Self {
        Self::Member(e)
    }
}

/// Why this member's own gate character was switched off.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OffReason {
    /// A re-check found it outside the access policy (ADR 0014).
    NotAllowed,
    /// The ACL in force doesn't list it (ADR 0018).
    NotAdmitted,
}

/// One character checked against an access policy ([`check_policy`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PolicyCheck {
    /// Never [`Verdict::NotAdmitted`]: no ACL is involved.
    pub verdict: Verdict,
    /// Its corporation and alliance, if ESI gave them.
    pub affiliation: Option<CharacterAffiliation>,
}

/// What [`check_policy`] found.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PolicyChecks {
    /// Every character asked about.
    pub characters: BTreeMap<u64, PolicyCheck>,
    /// ESI couldn't be reached, so every one of them is
    /// [`Verdict::Unverifiable`].
    pub unreachable: bool,
}

/// Checks `characters` against `policy` with one call to `lookup`, for a
/// map this installation isn't in (yet), or a character it doesn't switch
/// on: no cache is used, and nothing is written. A character ESI leaves out
/// of its answer is [`Verdict::Unverifiable`], as in a map's own checks.
pub async fn check_policy(
    lookup: &dyn AffiliationLookup,
    policy: &AccessPolicy,
    characters: &[u64],
    now: SystemTime,
) -> PolicyChecks {
    if characters.is_empty() {
        return PolicyChecks::default();
    }
    let answer = lookup.look_up(characters, now).await;
    let unreachable = answer.is_err();
    let answer = answer.unwrap_or_default();
    PolicyChecks {
        characters: characters
            .iter()
            .map(|&id| (id, policy_check(&answer, policy, id)))
            .collect(),
        unreachable,
    }
}

fn policy_check(answer: &LookedUp, policy: &AccessPolicy, id: u64) -> PolicyCheck {
    let affiliation = answer.found.iter().find(|a| a.character_id == id).copied();
    let verdict = match affiliation {
        Some(a) if policy.passes(a.corporation_id, a.alliance_id) => Verdict::Passes,
        Some(_) => Verdict::NotAllowed,
        None if answer.invalid.contains(&id) => Verdict::NotAllowed,
        None => Verdict::Unverifiable,
    };
    PolicyCheck {
        verdict,
        affiliation,
    }
}

/// Whether every one of `characters` may be switched on from the start in a
/// gated map with `policy` that this installation joins, or the first that
/// may not and why. Needs no open installation and writes nothing, so a
/// refused join leaves everything as it was.
///
/// Logins are checked first, as that needs no ESI: a character with
/// none that gives gate tokens is refused without telling ESI about it. The map's ACL can't be
/// checked yet: it arrives with the first sync, and a character it doesn't
/// list is switched off then.
pub async fn check_to_join(
    services: &dyn GateServices,
    policy: &AccessPolicy,
    characters: &[u64],
) -> Result<(), (u64, SwitchError)> {
    if let Some(&one_too_many) = characters.get(MAX_GATE_CHARACTERS) {
        let max = MAX_GATE_CHARACTERS;
        return Err((one_too_many, SwitchError::TooManyCharacters { max }));
    }
    for &id in characters {
        can_be_proven(services, id).await.map_err(|why| (id, why))?;
    }
    let now = services.now();
    let checked = check_policy(services.affiliations(), policy, characters, now).await;
    for (id, check) in checked.characters {
        passes(check.verdict).map_err(|why| (id, why))?;
    }
    Ok(())
}

fn passes(verdict: Verdict) -> Result<(), SwitchError> {
    match verdict {
        Verdict::Passes => Ok(()),
        Verdict::NotAllowed => Err(SwitchError::NotAllowed),
        Verdict::Unverifiable => Err(SwitchError::Unverifiable),
        Verdict::NotAdmitted => Err(SwitchError::NotOnAcl),
    }
}

async fn can_be_proven(services: &dyn GateServices, character_id: u64) -> Result<(), SwitchError> {
    match services.can_prove(character_id).await {
        Ok(true) => Ok(()),
        Ok(false) => Err(SwitchError::NoGateLogin),
        Err(e) => Err(SwitchError::GateLoginsUnreadable(e)),
    }
}

impl MapGate {
    /// Whether `character_id` may be switched on for the map: on its ACL,
    /// passing its policy (through the map's cache), with a login that gives gate tokens.
    pub async fn may_switch_on(&self, character_id: u64) -> Result<(), SwitchError> {
        if !self.admits(character_id) {
            return Err(SwitchError::NotOnAcl);
        }
        let checked = self
            .check(&[character_id])
            .await
            .map_err(|e| SwitchError::Unchecked(MemberError::Store(e)))?;
        let verdict = checked
            .get(&character_id)
            .map_or(Verdict::Unverifiable, |c| c.verdict);
        passes(verdict)?;
        can_be_proven(&*self.services, character_id).await
    }
}

/// Switches off each of `member`'s own characters the map's ACL doesn't
/// admit (ADR 0018): on start, and whenever the ACL or a switch changes.
/// The network isn't needed, so this also works before Tor is up. Runs
/// until `closing`.
pub(crate) async fn keep_admitted(member: Member, mut closing: watch::Receiver<bool>) {
    let Some(mut roles) = member.roles_changed() else {
        return;
    };
    let mut switches = member.switches_changed();
    loop {
        roles.mark_unchanged();
        switches.mark_unchanged();
        for id in member.switched_on() {
            if !member.admits(id) {
                member.switch_off_failing(id, OffReason::NotAdmitted).await;
            }
        }
        tokio::select! {
            Ok(()) = roles.changed() => {}
            Ok(()) = switches.changed() => {}
            _ = closing.wait_for(|c| *c) => return,
        }
    }
}

/// The report of a character switched off, or not, for `why`.
pub(crate) fn off_status(
    character_id: u64,
    why: OffReason,
    result: Result<Option<bool>, MemberError>,
) -> Option<Status> {
    match result {
        Ok(Some(last)) => Some(Status::CharacterSwitchedOff {
            character_id,
            why,
            last,
        }),
        Ok(None) | Err(MemberError::Stopped) => None,
        Err(e) => Some(Status::CharacterNotSwitchedOff {
            character_id,
            why,
            error: e.to_string(),
        }),
    }
}
