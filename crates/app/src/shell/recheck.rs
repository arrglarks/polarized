//! What a gated map's hourly re-check found (#194, spec #185 §5.4, §7.2):
//! the runtime re-checks the map's characters and its peers', and reports
//! here. A peer dropped and ESI unreachable within the grace period are
//! notices. A character of this installation's that has left the allowed
//! corporations and alliances is switched off, the same way the user would.

use super::*;

impl<S: Sink> Shell<S> {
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
                let id = *character_id;
                if !member.is_switched_on(id) {
                    return;
                }
                if let Err(e) = self.set_switch(member, id, false).await {
                    self.sink.emit(&Notice::BackgroundFailure {
                        message: format!("character {id} couldn't be switched off in {map}: {e}"),
                    });
                    return;
                }
                let character = self
                    .installation
                    .characters()
                    .into_iter()
                    .find(|c| c.id == id)
                    .map_or_else(|| id.to_string(), |c| c.name);
                if member.switched_on().is_empty() {
                    Notice::LastCharacterGone {
                        map_id: map_id.into(),
                        map,
                        character,
                    }
                } else {
                    Notice::CharacterSwitchedOff {
                        map_id: map_id.into(),
                        map,
                        character,
                    }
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
