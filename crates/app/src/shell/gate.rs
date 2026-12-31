//! Gated maps (ADR 0014) as the create and join dialogs see them: the access
//! policy a new map is created with, the policy picker's lookups, and what a
//! pasted gated invite allows.
//!
//! Lookups go to ESI's public routes over the clear net, never Tor (ADR
//! 0014). Public ESI has no name search, so names are resolved exactly,
//! as ESI matches them (ignoring case, and tickers too).

use std::collections::BTreeMap;
use std::time::SystemTime;

use polarized_esi::{Poller, PublicEsiError};
use polarized_gate::EsiAffiliations;
use polarized_runtime::{
    AccessPolicy, AffiliationLookup, Invite, InviteError, JoinError, LookedUp, LookupUnreachable,
    Verdict, check_policy,
};

use super::sharing::join_error;
use super::{Shell, Sink};
use crate::error::{CommandError, ErrorKind};
use crate::topic::{
    CharacterCheck, CharacterId, EntityName, GatePreview, InvitePreview, PolicyEntity, PolicyIds,
    PolicyKind, PolicyName,
};

/// NPC corporations' IDs, such as the starter corps every new character is
/// in. Not worth suggesting for a policy.
const NPC_CORPS: std::ops::Range<u32> = 1_000_000..2_000_000;

impl<S: Sink> Shell<S> {
    /// The corporations and alliances EVE calls `name`, corporations first,
    /// for the policy picker. Fails with `InvalidArgument` if there are none,
    /// and with `EsiUnreachable` if ESI can't be asked.
    pub async fn resolve_policy_name(
        &self,
        name: String,
    ) -> Result<Vec<PolicyEntity>, CommandError> {
        let name = name.trim();
        let unknown = || {
            CommandError::new(
                ErrorKind::InvalidArgument,
                format!("No corporation or alliance is called “{name}”. EVE needs the exact name."),
            )
        };
        if name.is_empty() {
            return Err(unknown());
        }
        let found = match self.shared.poller.resolve_name(name).await {
            Ok(found) => found,
            // Such as a name too long for ESI.
            Err(PublicEsiError::Refused) => Vec::new(),
            Err(PublicEsiError::Unreachable { .. }) => return Err(unreachable()),
        };
        // A character of that name is no policy entry.
        let found: Vec<_> = found.into_iter().filter_map(PolicyEntity::of).collect();
        if found.is_empty() {
            return Err(unknown());
        }
        Ok(found)
    }

    /// The corporations and alliances this installation's characters are in,
    /// in the order of the characters, NPC corporations left out: one-click
    /// suggestions for the policy picker. Fails with `EsiUnreachable` if ESI
    /// can't be asked.
    pub async fn policy_suggestions(&self) -> Result<Vec<PolicyEntity>, CommandError> {
        let characters: Vec<u64> = self
            .shared
            .characters
            .list()
            .into_iter()
            .map(|c| c.id)
            .collect();
        let looked_up = look_up(&self.shared.poller, &characters)
            .await
            .map_err(|LookupUnreachable| unreachable())?;
        let mut wanted: Vec<(u32, PolicyKind)> = Vec::new();
        for id in &characters {
            let Some(a) = looked_up.found.iter().find(|a| a.character_id == *id) else {
                continue;
            };
            if !NPC_CORPS.contains(&a.corporation_id) {
                wanted.push((a.corporation_id, PolicyKind::Corporation));
            }
            if let Some(alliance) = a.alliance_id {
                wanted.push((alliance, PolicyKind::Alliance));
            }
        }
        let mut seen = std::collections::BTreeSet::new();
        wanted.retain(|entry| seen.insert(*entry));
        let ids: Vec<u32> = wanted.iter().map(|(id, _)| *id).collect();
        let names = names(&self.shared.poller, &ids)
            .await
            .map_err(|LookupUnreachable| unreachable())?;
        Ok(wanted
            .into_iter()
            .filter_map(|(id, kind)| {
                Some(PolicyEntity {
                    id,
                    kind,
                    name: names.get(&id)?.clone(),
                })
            })
            .collect())
    }

    /// What `invite` (as pasted) is for, without joining: its map's name
    /// and, for a gated map, its access policy by name and each of this
    /// installation's characters checked against it now. ESI being
    /// unreachable doesn't fail the preview; it shows in the result. If this
    /// installation is in the map already, only its name here. Fails with
    /// `InvalidArgument` if the text isn't a usable invite, or doesn't match
    /// the map with its ID.
    pub async fn preview_invite(&self, invite: String) -> Result<InvitePreview, CommandError> {
        let invite = parse_invite(&invite)?;
        let name = invite.name().to_string();
        if let Some(member) = self.shared.installation.member(invite.map_id()) {
            if !member.matches(&invite) {
                return Err(join_error(JoinError::Mismatch));
            }
            let here = self.model().names.get(&invite.map_id()).cloned();
            return Ok(InvitePreview {
                name: here.unwrap_or(name),
                already_in: true,
                gate: None,
            });
        }
        let Some(policy) = invite.policy() else {
            return Ok(InvitePreview {
                name,
                already_in: false,
                gate: None,
            });
        };
        let characters = self.shared.characters.list();
        let ids: Vec<u64> = characters.iter().map(|c| c.id).collect();
        let lookup = EsiAffiliations(&*self.shared.poller);
        let checked = check_policy(&lookup, policy, &ids, SystemTime::now()).await;
        let mut wanted: Vec<u32> = policy
            .corp_ids()
            .iter()
            .chain(policy.alliance_ids())
            .copied()
            .collect();
        for a in checked.characters.values().filter_map(|c| c.affiliation) {
            wanted.push(a.corporation_id);
            wanted.extend(a.alliance_id);
        }
        wanted.sort_unstable();
        wanted.dedup();
        let names = names(&self.shared.poller, &wanted).await;
        let names_unreachable = names.is_err();
        let names = names.unwrap_or_default();
        let entity = |id: u32| EntityName {
            id,
            name: names.get(&id).cloned(),
        };
        let policy_names = policy
            .corp_ids()
            .iter()
            .map(|id| (*id, PolicyKind::Corporation))
            .chain(
                policy
                    .alliance_ids()
                    .iter()
                    .map(|id| (*id, PolicyKind::Alliance)),
            )
            .map(|(id, kind)| PolicyName {
                id,
                kind,
                name: names.get(&id).cloned(),
            })
            .collect();
        let checks = characters
            .into_iter()
            .map(|c| {
                let check = checked.characters.get(&c.id);
                let found = check.and_then(|c| c.affiliation);
                let verdict = check.map_or(Verdict::Unverifiable, |c| c.verdict).into();
                CharacterCheck {
                    character_id: CharacterId(c.id),
                    name: c.name,
                    verdict,
                    corporation: found.map(|a| entity(a.corporation_id)),
                    alliance: found.and_then(|a| a.alliance_id).map(entity),
                }
            })
            .collect();
        Ok(InvitePreview {
            name,
            already_in: false,
            gate: Some(GatePreview {
                policy: policy_names,
                names_unreachable,
                characters: checks,
            }),
        })
    }
}

/// `text` as an invite, or why it isn't one.
pub(super) fn parse_invite(text: &str) -> Result<Invite, CommandError> {
    text.parse().map_err(|e: InviteError| {
        CommandError::new(
            ErrorKind::InvalidArgument,
            format!("this isn't a usable invite: {e}"),
        )
    })
}

/// Looks `characters` up on ESI now.
async fn look_up(poller: &Poller, characters: &[u64]) -> Result<LookedUp, LookupUnreachable> {
    if characters.is_empty() {
        return Ok(LookedUp::default());
    }
    EsiAffiliations(poller)
        .look_up(characters, SystemTime::now())
        .await
}

/// The names of characters, corporations and alliances `ids`. An ID ESI
/// doesn't know is left out.
pub(super) async fn names(
    poller: &Poller,
    ids: &[u32],
) -> Result<BTreeMap<u32, String>, LookupUnreachable> {
    if ids.is_empty() {
        return Ok(BTreeMap::new());
    }
    let named = match poller.names(ids).await {
        Ok(named) => named,
        // One unknown ID fails the whole request: ask one by one.
        Err(PublicEsiError::Refused) => {
            let mut named = Vec::new();
            for id in ids {
                match poller.names(&[*id]).await {
                    Ok(one) => named.extend(one),
                    Err(PublicEsiError::Refused) => {}
                    Err(PublicEsiError::Unreachable { .. }) => return Err(LookupUnreachable),
                }
            }
            named
        }
        Err(PublicEsiError::Unreachable { .. }) => return Err(LookupUnreachable),
    };
    Ok(named.into_iter().map(|e| (e.id, e.name)).collect())
}

/// The access policy `ids` make, or why they can't be one.
pub(super) fn access_policy(ids: PolicyIds) -> Result<AccessPolicy, CommandError> {
    AccessPolicy::new(ids.corp_ids, ids.alliance_ids).map_err(|_| {
        CommandError::new(
            ErrorKind::InvalidArgument,
            format!(
                "a gated map needs 1 to {} corps and alliances",
                AccessPolicy::MAX_IDS
            ),
        )
    })
}

pub(super) fn unreachable() -> CommandError {
    CommandError::new(
        ErrorKind::EsiUnreachable,
        "Can't reach the EVE servers to look that up. Try again in a moment.",
    )
}
