//! What a gated map's hourly re-check found (#194, ADR 0014):
//! the runtime re-checks the map's characters and its peers', and reports
//! here. A peer dropped and ESI unreachable within the grace period are
//! notices. A character of this installation's that has left the allowed
//! corporations and alliances, or that a new ACL left out (ADR 0018), is
//! switched off, the same way the user would.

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

    /// Test fixture: hands the shell `status` as if map `map_id`'s runtime
    /// had reported it, such as a re-check's findings. Built only with the
    /// `fixtures` feature.
    #[cfg(feature = "fixtures")]
    pub fn report_status(&self, map_id: &UiMapId, status: Status) {
        if let Ok(member) = self.member(map_id) {
            member.inject_status(status);
        }
    }
}

impl<S: Sink> Shared<S> {
    /// Acts on what `member`'s re-check reported.
    pub(super) async fn gate_status(&self, member: &Member, status: &Status) {
        let map_id = member.map_id();
        let map = self.model().names.get(&map_id).cloned().unwrap_or_default();
        let notice = match status {
            Status::PeerDropped { peer, reason } => Notice::PeerDropped {
                map_id: map_id.into(),
                map,
                peer: sharing::short(peer.as_str()),
                gate: (*reason).into(),
            },
            Status::CharacterNotAllowed { character_id } => {
                let Some((character, last)) = self.switched_off(member, *character_id, &map).await
                else {
                    return;
                };
                let map_id = map_id.into();
                if last {
                    Notice::LastCharacterGone {
                        map_id,
                        map,
                        character,
                    }
                } else {
                    Notice::CharacterSwitchedOff {
                        map_id,
                        map,
                        character,
                    }
                }
            }
            Status::CharacterNotAdmitted { character_id } => {
                let Some((character, last)) = self.switched_off(member, *character_id, &map).await
                else {
                    return;
                };
                Notice::RemovedFromAcl {
                    map_id: map_id.into(),
                    map,
                    character,
                    last,
                }
            }
            Status::EsiUnreachableInGrace { .. } => Notice::EsiUnreachableInGrace {
                map_id: map_id.into(),
                map,
            },
            _ => return,
        };
        self.sink.emit(&notice);
    }
}

impl<S: Sink> Shared<S> {
    /// Switches this installation's character `id` off for `member`'s map
    /// (named `map`), the same way the user would. Returns its name, and
    /// whether it was the last one switched on there; `None` if it wasn't
    /// on, or couldn't be switched off (reported as a background failure).
    async fn switched_off(&self, member: &Member, id: u64, map: &str) -> Option<(String, bool)> {
        if !member.is_switched_on(id) {
            return None;
        }
        if let Err(e) = self.set_switch(member, id, false).await {
            self.sink.emit(&Notice::BackgroundFailure {
                message: format!("character {id} couldn't be switched off in {map}: {e}"),
            });
            return None;
        }
        let character = self
            .installation
            .characters()
            .into_iter()
            .find(|c| c.id == id)
            .map_or_else(|| id.to_string(), |c| c.name);
        Some((character, member.switched_on().is_empty()))
    }
}
