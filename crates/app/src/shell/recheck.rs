//! What a gated map's hourly re-check found (#194, ADR 0014):
//! the runtime re-checks the map's characters and its peers', and reports
//! here, for notices. A character of this installation's that has left the
//! allowed corporations and alliances, or that a new ACL left out (ADR
//! 0018), is already switched off by then, unless that couldn't be saved.

use super::*;

impl<S: Sink> Shell<S> {
    /// Test fixture: signs an ACL for gated map `map_id` with this
    /// member's signing key, as the map's owner or a manager. Built only with the
    /// `fixtures` feature.
    #[cfg(feature = "fixtures")]
    pub async fn sign_acl_fixture(&self, map_id: &UiMapId, enabled: bool, characters: Vec<u64>) {
        let member = self.member(map_id).expect("a map");
        member.sign_acl(enabled, characters).await.expect("signed");
    }

    /// Test fixture: signs `homes` for map `map_id` without changing its
    /// document. Built only with the `fixtures` feature.
    #[cfg(feature = "fixtures")]
    pub async fn sign_homes_fixture(&self, map_id: &UiMapId, homes: Vec<u32>) {
        let member = self.member(map_id).expect("a map");
        let homes = homes.into_iter().map(SystemId).collect();
        member.sign_homes_alone(homes).await.expect("signed");
    }

    /// Test fixture: hands the shell `status` as if map `map_id`'s runtime
    /// had reported it, such as a re-check's findings. Built only with the
    /// `fixtures` feature.
    #[cfg(feature = "fixtures")]
    pub fn report_status(&self, map_id: &UiMapId, status: Status) {
        if let Ok(member) = self.member(map_id) {
            member.inject_status(status);
        }
    }

    /// Test fixture: map `map_id`'s status stream from now on, as the shell
    /// gets it. Built only with the `fixtures` feature.
    #[cfg(feature = "fixtures")]
    pub fn statuses(&self, map_id: &UiMapId) -> broadcast::Receiver<Status> {
        self.member(map_id).expect("a map").status()
    }

    /// Test fixture: keeps the shell from reading any map again until what it
    /// returns is dropped. A map's status stream waits meanwhile, once the
    /// shell gets to a status that has it read the map again. Built only with
    /// the `fixtures` feature.
    #[cfg(feature = "fixtures")]
    pub async fn hold_rereading(&self) -> tokio::sync::MutexGuard<'_, ()> {
        self.shared.rereading.lock().await
    }
}

impl<S: Sink> Shared<S> {
    /// Gives the notice for what `member`'s gate reported.
    pub(super) fn gate_status(&self, member: &Member, status: &Status) {
        let map_id = member.map_id();
        let map = self.model().names.get(&map_id).cloned().unwrap_or_default();
        let notice = match status {
            Status::PeerDropped { peer, reason } => Notice::PeerDropped {
                map_id: map_id.into(),
                map,
                peer: sharing::short(peer.as_str()),
                gate: (*reason).into(),
            },
            Status::CharacterSwitchedOff {
                character_id,
                why,
                last,
            } => {
                let map_id = map_id.into();
                let character = self.character_name(*character_id);
                match (why, *last) {
                    (OffReason::NotAdmitted, last) => Notice::RemovedFromAcl {
                        map_id,
                        map,
                        character,
                        last,
                    },
                    (OffReason::NotAllowed, true) => Notice::LastCharacterGone {
                        map_id,
                        map,
                        character,
                    },
                    (OffReason::NotAllowed, false) => Notice::CharacterSwitchedOff {
                        map_id,
                        map,
                        character,
                    },
                }
            }
            Status::CharacterNotSwitchedOff {
                character_id,
                error,
                ..
            } => Notice::BackgroundFailure {
                message: format!(
                    "character {character_id} couldn't be switched off in {map}: {error}"
                ),
            },
            Status::EsiUnreachableInGrace { .. } => Notice::EsiUnreachableInGrace {
                map_id: map_id.into(),
                map,
            },
            _ => return,
        };
        self.sink.emit(&notice);
    }

    /// This installation's character `id`'s name.
    fn character_name(&self, id: u64) -> String {
        self.installation
            .characters()
            .into_iter()
            .find(|c| c.id == id)
            .map_or_else(|| id.to_string(), |c| c.name)
    }
}
