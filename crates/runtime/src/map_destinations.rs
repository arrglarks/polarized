//! Map-wide destinations as this member edits them (spec #614, D2 to D8).
//!
//! They are in the shared document, unsigned. In a map with an owner key only
//! the owner and the managers edit them, which, as for the map's name, only
//! the member's own app enforces (ADR 0018): an entry that comes from a peer
//! is taken, whoever wrote it.

use std::fmt;

use polarized_core::{EditError, MapDocument, RemovedMapDestination, SystemId, Timestamp};

use crate::MemberError;
use crate::member::Member;

/// The most map-wide destinations a map can be given (D8). Edits made at once
/// by several members can take it past that.
pub const MAX_MAP_DESTINATIONS: usize = 100;

/// Why a member can't change the map-wide destinations. Nothing was written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MapDestinationsRefused {
    /// It is neither the owner nor a manager, in a map with an owner key.
    NotPermitted,
    /// The system is a home, which is a destination already (D6).
    Home,
    /// There are [`MAX_MAP_DESTINATIONS`] or more, homes not counted.
    TooMany,
}

impl fmt::Display for MapDestinationsRefused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotPermitted => f.write_str(
                "only the map's owner or a manager can change its map-wide destinations",
            ),
            Self::Home => f.write_str("the map's homes are destinations for everyone already"),
            Self::TooMany => write!(
                f,
                "a map can have at most {MAX_MAP_DESTINATIONS} map-wide destinations; \
                 remove one first"
            ),
        }
    }
}

impl std::error::Error for MapDestinationsRefused {}

impl Member {
    /// Makes `system` a destination for every member. Does nothing if it is
    /// one already. Refused with [`MemberError::MapDestinations`] unless this
    /// member [may edit the homes](Self::may_edit_homes), if the system is a
    /// home, or if there are [`MAX_MAP_DESTINATIONS`] that aren't homes.
    pub async fn add_map_destination(
        &self,
        system: SystemId,
        at: Timestamp,
    ) -> Result<(), MemberError> {
        self.edit_map_destinations(move |doc| {
            let state = doc.state().map_err(|_| EditError::NotInitialised)?;
            if state.is_home(system) {
                return Ok(Err(MapDestinationsRefused::Home));
            }
            let listed = &state.map_destinations;
            // A home can have an entry left over, with no icon to remove it.
            let count = listed.keys().filter(|s| !state.is_home(**s)).count();
            if count >= MAX_MAP_DESTINATIONS && !listed.contains_key(&system) {
                return Ok(Err(MapDestinationsRefused::TooMany));
            }
            doc.add_map_destination(system, at).map(Ok)
        })
        .await
    }

    /// Takes `system` off the map-wide destinations. Returns what
    /// [`undo_remove_map_destination`](Self::undo_remove_map_destination)
    /// needs, or `None` if it wasn't one. Refused as
    /// [`add_map_destination`](Self::add_map_destination) is to a member that
    /// may not edit the homes.
    pub async fn remove_map_destination(
        &self,
        system: SystemId,
    ) -> Result<Option<RemovedMapDestination>, MemberError> {
        self.edit_map_destinations(move |doc| doc.remove_map_destination(system).map(Ok))
            .await
    }

    /// Puts back the map-wide destination `removed`, unless it is listed
    /// again or a home now (see
    /// [`MapDocument::undo_remove_map_destination`]). It isn't held to the
    /// limit, but refused to a member that may not edit the homes any more
    /// (L10), and with [`EditError::OtherEpoch`] once the map has started a
    /// new epoch.
    pub async fn undo_remove_map_destination(
        &self,
        removed: RemovedMapDestination,
    ) -> Result<(), MemberError> {
        self.edit_map_destinations(move |doc| doc.undo_remove_map_destination(&removed).map(Ok))
            .await
    }

    /// Test fixture: writes these entries straight into the document, as a
    /// modified client does. Built only with the `fixtures` feature.
    #[cfg(feature = "fixtures")]
    pub async fn write_map_destinations(
        &self,
        systems: Vec<SystemId>,
        at: Timestamp,
    ) -> Result<(), MemberError> {
        self.edit(move |doc| {
            let mut systems = systems.into_iter();
            systems.try_for_each(|system| doc.add_map_destination(system, at))
        })
        .await
    }

    /// Makes `edit` if this member may edit the homes. That is checked on the
    /// actor, so that a role lost while the edit waited its turn counts.
    async fn edit_map_destinations<T: Send + 'static>(
        &self,
        edit: impl FnOnce(&mut MapDocument) -> Result<Result<T, MapDestinationsRefused>, EditError>
        + Send
        + 'static,
    ) -> Result<T, MemberError> {
        let member = self.clone();
        self.edit(move |doc| {
            if !member.may_edit_homes() {
                return Ok(Err(MapDestinationsRefused::NotPermitted));
            }
            edit(doc)
        })
        .await?
        .map_err(MemberError::MapDestinations)
    }
}
