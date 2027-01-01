//! Sharing maps: Tor status, invites, joining and leaving, and how each map
//! stands with its peers (the `maps` and `active_map_peers` topics).

use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::Duration;

use polarized_net_arti::TorStatus;
use polarized_runtime::{
    AFFILIATION_GRACE, Checked, GateReason, JoinError, JoinOutcome, LeaveError, MapId, Offline,
    PeerState, RefusalReason, Transport, Verdict,
};
use tokio::sync::watch;

use super::changes::Change;
use super::names::EsiNames;
use super::{Model, Shared, Shell, Sink};
use crate::error::{CommandError, ErrorKind};
use crate::topic::{
    self, CharacterId, EntityName, GateCharacterLine, GateStanding, LeaveOutcome, MapEntry, Notice,
    PeerEntry, PeerLine, PeersGate, PolicyKind, PolicyName, TorState, UiMapId,
};

/// How long [`Shell::copy_invite`] waits for the map's onion service to come
/// up, since the invite starts with its address. Tor creates the address
/// before it has bootstrapped, so this is only reached when the service
/// couldn't be started, which is tried again after a while. The wait for the
/// map's earlier writes after it has no limit.
pub const INVITE_TIMEOUT: Duration = Duration::from_secs(10);

/// How the installation reaches peers: the transport its maps listen and
/// dial on, and how far Tor has got, for the `installation` topic.
pub struct Network {
    pub transport: Arc<dyn Transport>,
    pub tor: watch::Receiver<TorStatus>,
}

impl Network {
    /// No network: maps never reach a peer, and Tor never gets past
    /// bootstrapping. For tests of everything but sharing.
    pub fn offline() -> Self {
        let (_, tor) = watch::channel(TorStatus::Bootstrapping { percent: 0 });
        Self {
            transport: Arc::new(Offline),
            tor,
        }
    }
}

impl<S: Sink> Shell<S> {
    /// The `active_map_peers` topic's current value.
    pub fn get_active_map_peers(&self) -> topic::ActiveMapPeers {
        self.shared.peers_topic(&self.model())
    }

    /// Puts an invite to map `map_id` on the clipboard: anyone who has it can
    /// join the map, so it goes only to the people meant to.
    ///
    /// Fails if the map hasn't arrived yet (a joined map before its first
    /// sync), or if its onion service hasn't come up within
    /// [`INVITE_TIMEOUT`]. Waits for the map's earlier writes for as long as
    /// they take.
    pub async fn copy_invite(&self, map_id: UiMapId) -> Result<(), CommandError> {
        let member = self.member(&map_id)?;
        if self.model().waiting.contains(&member.map_id()) {
            return Err(CommandError::new(
                ErrorKind::Map,
                "this map hasn't arrived yet; you can invite others once it has synced with a member",
            ));
        }
        // Only this is limited, not `invite`: that also waits for the map's
        // earlier writes, which take long on a slow disk but do end.
        tokio::time::timeout(INVITE_TIMEOUT, member.wait_for_onion_service())
            .await
            .map_err(|_| {
                CommandError::new(
                    ErrorKind::Network,
                    "the map's onion service isn't up yet, so the invite can't name it; try again in a moment",
                )
            })??;
        let invite = member.invite().await?;
        self.write_clipboard(invite.to_string()).await
    }

    /// Joins the map `invite` (as pasted by the user) invites to, and makes
    /// it the active map. Its document arrives with the first sync with a
    /// member; until then the `maps` topic shows it as not `arrived` and it
    /// can't be edited. Characters start switched off for it.
    ///
    /// If this installation is in the map already, that only adds the
    /// invite's addresses to the map's known peers, and
    /// [`Notice::AddressesAdded`] says how many are new.
    pub async fn join_map(&self, invite: String) -> Result<UiMapId, CommandError> {
        let invite = super::gate::parse_invite(&invite)?;
        let name = invite.name().to_string();
        let gated = invite.policy().is_some();
        let _adding = self.adding_or_leaving.lock().await;
        let joined = self
            .shared
            .installation
            .join(invite)
            .await
            .map_err(join_error)?;
        let member = joined.member;
        let id = member.map_id();
        if let JoinOutcome::AddedAddresses(added) = joined.outcome {
            let here = {
                let mut model = self.model();
                model.set_active(Some(id));
                self.shared.changed(&model, Change::ActiveMap);
                model.names.get(&id).cloned()
            };
            self.remember_active_or_say("the invite's map").await;
            self.sink().emit(&Notice::AddressesAdded {
                map_id: id.into(),
                name: here.unwrap_or(name),
                added: count(added),
            });
            return Ok(id.into());
        }
        self.watch(&member);
        {
            let mut model = self.model();
            model.names.insert(id, name.clone());
            model.waiting.insert(id);
            model.set_active(Some(id));
            self.shared.changed(&model, Change::MapAddedOrLeft);
        }
        // In case it arrived before its status was watched. Not after saving:
        // on a slow disk that would push a map again that arrived meanwhile.
        self.shared.map_changed(&member).await;
        self.remember_active_or_say("the joined map").await;
        if gated {
            self.check_gate_characters(&member, &self.character_ids())
                .await;
            // Characters start switched off, and only one that passes the
            // policy can be switched on: until then the map can't arrive.
            self.sink().emit(&Notice::GatedMapJoined {
                map_id: id.into(),
                name,
            });
        }
        Ok(id.into())
    }

    /// Leaves the map `map_id`: stops it, takes its onion service down and
    /// deletes it from this installation. Its characters go from the roster
    /// of the members connected right now; nothing else is announced to the
    /// others. Another map, if any, becomes the active map. The UI asks the
    /// user first.
    ///
    /// The owner of a gated map is asked again, since nobody could change
    /// its managers after it left: then nothing changes until
    /// [`leave_map_anyway`](Self::leave_map_anyway).
    pub async fn leave_map(&self, map_id: UiMapId) -> Result<LeaveOutcome, CommandError> {
        let member = self.member(&map_id)?;
        if super::ownership::is_owner(&member) {
            let map = self.model().names.get(&member.map_id()).cloned();
            return Ok(LeaveOutcome::NeedsOwnerConfirmation {
                map: map.unwrap_or_default(),
            });
        }
        self.leave(map_id).await
    }

    /// Leaves the map `map_id` though this member owns it, once the user has
    /// said yes to [`LeaveOutcome::NeedsOwnerConfirmation`].
    pub async fn leave_map_anyway(&self, map_id: UiMapId) -> Result<LeaveOutcome, CommandError> {
        self.leave(map_id).await
    }

    async fn leave(&self, map_id: UiMapId) -> Result<LeaveOutcome, CommandError> {
        let id = self.known_map(&map_id)?;
        let _leaving = self.adding_or_leaving.lock().await;
        let left = self.shared.installation.leave(id).await;
        if let Err(e @ (LeaveError::UnknownMap | LeaveError::ShutDown)) = left {
            return Err(leave_error(e));
        }
        // Otherwise the map has stopped, even if its files couldn't all be
        // deleted: it is gone from this run either way.
        if let Some(watcher) = self.watchers().remove(&id) {
            watcher.abort();
        }
        self.shared.sync_waits().forget(id);
        {
            let mut model = self.model();
            model.forget_map(id);
            if model.active == Some(id) {
                let first = model.first_map();
                model.set_active(first);
            }
            self.shared.changed(&model, Change::MapAddedOrLeft);
        }
        let remembered = self.remember_active().await;
        left.map_err(leave_error)?;
        remembered?;
        Ok(LeaveOutcome::Left)
    }
}

impl<S: Sink> Shared<S> {
    /// The `maps` topic, from `model` and each map's peers.
    pub(super) fn maps_topic(&self, model: &Model) -> topic::Maps {
        let maps = model
            .in_order()
            .into_iter()
            .map(|(id, name)| {
                let mut entry = MapEntry {
                    map_id: id.into(),
                    name: name.to_owned(),
                    active: model.active == Some(id),
                    arrived: !model.waiting.contains(&id),
                    reachable_peers: 0,
                    known_peers: 0,
                    last_synced_at: None,
                    refusal: None,
                    gated: false,
                    may_rename: false,
                };
                if let Some(member) = self.installation.member(id) {
                    entry.gated = member.policy().is_some();
                    entry.may_rename = member.may_rename();
                    let peers = member.peers();
                    entry.known_peers = count(member.known_peers().len());
                    let in_state = |state| peers.values().filter(|p| p.state == state).count();
                    entry.reachable_peers = count(match in_state(PeerState::Connected) {
                        0 => 0,
                        connected => connected + in_state(PeerState::OnlineIndirect),
                    });
                    entry.last_synced_at = peers
                        .values()
                        .filter_map(|p| p.synced_at)
                        .max()
                        .map(Into::into);
                    entry.refusal = peers.values().find_map(|p| match p.state {
                        PeerState::Refused(reason) => Some(reason.into()),
                        _ => None,
                    });
                }
                entry
            })
            .collect();
        topic::Maps { maps }
    }

    /// The `active_map_peers` topic: the active map's known peers and any
    /// other peer it has dealt with, by address, and for a gated map how it
    /// is gated and each peer's gate characters. Names not known yet are
    /// asked for, and the topic is pushed again once they arrive.
    pub(super) fn peers_topic(&self, model: &Model) -> topic::ActiveMapPeers {
        let Some(member) = model.active.and_then(|id| self.installation.member(id)) else {
            return topic::ActiveMapPeers {
                map_id: model.active.map(Into::into),
                peers: Vec::new(),
                gate: None,
                ownership: None,
            };
        };
        let mut names = self.esi_names();
        let statuses = member.peers();
        let dropped = member.dropped_peers();
        let mut gate_characters = member.peer_gate_characters();
        let connected = statuses.values().any(|s| s.state == PeerState::Connected);
        let mut addresses: BTreeSet<_> = member.known_peers().into_iter().collect();
        addresses.extend(statuses.keys().cloned());
        let peers = addresses
            .into_iter()
            .map(|address| {
                let status = statuses.get(&address);
                let state = match status.map(|s| s.state) {
                    Some(PeerState::Connected) => PeerLine::Connected,
                    Some(PeerState::OnlineIndirect) => PeerLine::OnlineIndirect,
                    Some(PeerState::Unreachable { since }) => PeerLine::Unreachable {
                        since: since.into(),
                    },
                    Some(PeerState::Refused(RefusalReason::TheirCharactersRefused(
                        GateReason::NotAllowed,
                    ))) if dropped.contains_key(&address) => PeerLine::Dropped {
                        retry_at: dropped[&address].retry_at.into(),
                    },
                    Some(PeerState::Refused(reason)) => PeerLine::Refused {
                        reason: reason.into(),
                    },
                    // Such as after a restart, until it is dialed again.
                    _ if dropped.contains_key(&address) => PeerLine::Dropped {
                        retry_at: dropped[&address].retry_at.into(),
                    },
                    None if connected => PeerLine::NotOnline,
                    _ => PeerLine::Connecting,
                };
                let characters = gate_characters
                    .remove(&address)
                    .unwrap_or_default()
                    .into_iter()
                    .map(|(id, checked)| gate_character(&mut names, id, checked))
                    .collect();
                PeerEntry {
                    short_address: short(address.as_str()),
                    address: address.as_str().to_owned(),
                    state,
                    synced_at: status.and_then(|s| s.synced_at).map(Into::into),
                    characters,
                }
            })
            .collect();
        let gate = member.policy().map(|policy| {
            let policy = policy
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
                    name: names.get(id.into()),
                })
                .collect();
            let shown_as = self
                .characters
                .list()
                .into_iter()
                .filter(|c| member.is_switched_on(c.id))
                .map(|c| c.name)
                .collect();
            let acl = self.acl_view(&member, model, &mut names);
            PeersGate {
                policy,
                shown_as,
                acl,
            }
        });
        if names.waiting() {
            self.names_wanted.notify_one();
        }
        topic::ActiveMapPeers {
            map_id: Some(member.map_id().into()),
            peers,
            gate,
            ownership: super::ownership::controls(
                &member,
                super::ownership::roster_of(model, &member),
            ),
        }
    }
}

/// Pushes the `installation` topic whenever Tor's status changes.
pub(super) async fn push_tor<S: Sink>(shared: Arc<Shared<S>>, mut tor: watch::Receiver<TorStatus>) {
    while tor.changed().await.is_ok() {
        let state = TorState::from(*tor.borrow_and_update());
        let mut model = shared.model();
        if model.tor != state {
            model.tor = state;
            shared.sink.emit(&model.installation());
        }
    }
}

/// A peer's gate character `id` as this member last `checked` it, with
/// the names known so far.
fn gate_character(names: &mut EsiNames, id: u64, checked: Checked) -> GateCharacterLine {
    let affiliation = checked.affiliation;
    let mut entity = |id: u32| EntityName {
        id,
        name: names.get(id.into()),
    };
    let corporation = affiliation.map(|a| entity(a.corporation_id));
    let alliance = affiliation.and_then(|a| a.alliance_id).map(entity);
    let gate = match (checked.verdict, affiliation) {
        (Verdict::Passes, Some(a)) if checked.in_grace => GateStanding::Grace {
            checked_at: a.checked_at.into(),
            until: (a.checked_at + AFFILIATION_GRACE).into(),
        },
        (Verdict::Passes, Some(a)) => GateStanding::Passes {
            checked_at: a.checked_at.into(),
        },
        (Verdict::NotAllowed, _) => GateStanding::NotAllowed,
        (Verdict::NotAdmitted, _) => GateStanding::NotAdmitted,
        (Verdict::Passes | Verdict::Unverifiable, _) => GateStanding::Unverifiable,
    };
    GateCharacterLine {
        character_id: CharacterId(id),
        name: names.get(id),
        corporation,
        alliance,
        left_out: gate.left_out(),
        gate,
    }
}

/// What a joined map that hasn't arrived is called after a restart, when
/// its invite's name is no longer known.
pub(super) fn unnamed(id: MapId) -> String {
    format!("Joined map {}", &id.to_string()[..8])
}

/// The start of an onion address, for showing.
pub(super) fn short(address: &str) -> String {
    format!("{}…", address.get(..10).unwrap_or(address))
}

pub(super) fn count(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

pub(super) fn join_error(e: JoinError) -> CommandError {
    match e {
        JoinError::Mismatch => CommandError::new(ErrorKind::InvalidArgument, e),
        JoinError::ShutDown => CommandError::new(ErrorKind::ShutDown, e),
        JoinError::Refused { why, .. } => why.into(),
        JoinError::Store(e) => e.into(),
    }
}

fn leave_error(e: LeaveError) -> CommandError {
    match e {
        LeaveError::UnknownMap => CommandError::new(ErrorKind::UnknownMap, e),
        LeaveError::ShutDown => CommandError::new(ErrorKind::ShutDown, e),
        LeaveError::Transport(_) => CommandError::new(ErrorKind::Network, e),
        LeaveError::Store(e) => e.into(),
    }
}
