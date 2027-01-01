//! Systems on the map and the map's homes.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::time::Timestamp;

/// An EVE solar system ID, e.g. `31000005` (Thera).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct SystemId(pub u32);

impl fmt::Display for SystemId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

/// A system on the map, with the annotations members have added to it.
///
/// Only per-map annotations are stored here. Class, region and statics come
/// from static data and are never stored in the map.
///
/// Systems are never deleted from a map; pruning happens only during a re-base
/// into a new epoch (ADR 0002). Being a home is a map-level fact held in
/// [`Homes`], not a flag on the system.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct System {
    pub id: SystemId,
    /// A member-chosen label, e.g. `"C5 static"`.
    pub label: Option<String>,
    /// Free-form notes.
    pub notes: Option<String>,
    /// Whether the system has a pin, which anchors its chain, or the system
    /// alone if it isn't connected (ADR 0024).
    pub pinned: bool,
    /// When the system first appeared on the map. Written once, never changed.
    pub added_at: Timestamp,
    /// When a removal by a version before ADR 0024 took the system off the
    /// map, if it is removed (ADR 0011). A removed system isn't deleted, and adding it again
    /// clears the mark. Last writer wins; no author.
    #[serde(default)]
    pub removed_at: Option<Timestamp>,
}

impl System {
    /// A newly added system with no annotations.
    pub fn new(id: SystemId, added_at: Timestamp) -> Self {
        Self {
            id,
            label: None,
            notes: None,
            pinned: false,
            added_at,
            removed_at: None,
        }
    }
}

/// The map's home systems: one or more, in the order they were added, with no
/// duplicates. Chains are anchored at homes.
///
/// Deserialising rejects an empty list or duplicates.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "Vec<SystemId>", into = "Vec<SystemId>")]
pub struct Homes(Vec<SystemId>);

/// Error returned when removing the only remaining home.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LastHome(pub SystemId);

impl fmt::Display for LastHome {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "system {} is the map's only home", self.0)
    }
}

impl std::error::Error for LastHome {}

/// Error returned when deserialising an invalid list of homes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InvalidHomes {
    Empty,
    Duplicate(SystemId),
}

impl fmt::Display for InvalidHomes {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => f.write_str("a map needs at least one home"),
            Self::Duplicate(id) => write!(f, "system {id} is listed as a home twice"),
        }
    }
}

impl std::error::Error for InvalidHomes {}

impl Homes {
    /// A list holding just `home`.
    pub fn new(home: SystemId) -> Self {
        Self(vec![home])
    }

    /// Adds `home` at the end, unless it is already a home.
    pub fn add(&mut self, home: SystemId) {
        if !self.contains(home) {
            self.0.push(home);
        }
    }

    /// Removes `home`. Removing a system that isn't a home does nothing.
    /// Fails, leaving the list unchanged, if `home` is the only one left.
    pub fn remove(&mut self, home: SystemId) -> Result<(), LastHome> {
        if self.0 == [home] {
            return Err(LastHome(home));
        }
        self.0.retain(|&h| h != home);
        Ok(())
    }

    pub fn contains(&self, system: SystemId) -> bool {
        self.0.contains(&system)
    }

    pub fn as_slice(&self) -> &[SystemId] {
        &self.0
    }
}

impl TryFrom<Vec<SystemId>> for Homes {
    type Error = InvalidHomes;

    fn try_from(list: Vec<SystemId>) -> Result<Self, Self::Error> {
        if list.is_empty() {
            return Err(InvalidHomes::Empty);
        }
        for (i, id) in list.iter().enumerate() {
            if list[..i].contains(id) {
                return Err(InvalidHomes::Duplicate(*id));
            }
        }
        Ok(Self(list))
    }
}

impl From<Homes> for Vec<SystemId> {
    fn from(homes: Homes) -> Self {
        homes.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const J1: SystemId = SystemId(31000001);
    const J2: SystemId = SystemId(31000002);

    #[test]
    fn homes_start_with_one_and_ignore_duplicates() {
        let mut homes = Homes::new(J1);
        homes.add(J2);
        homes.add(J1);
        assert_eq!(homes.as_slice(), [J1, J2]);
        assert!(homes.contains(J2));
    }

    #[test]
    fn the_last_home_cannot_be_removed() {
        let mut homes = Homes::new(J1);
        homes.add(J2);
        assert_eq!(homes.remove(J1), Ok(()));
        assert_eq!(homes.remove(J2), Err(LastHome(J2)));
        assert_eq!(homes.as_slice(), [J2]);
    }

    #[test]
    fn homes_are_validated_when_deserialised() {
        assert!(serde_json::from_str::<Homes>("[]").is_err());
        assert!(serde_json::from_str::<Homes>("[31000001,31000001]").is_err());
        let homes: Homes = serde_json::from_str("[31000001,31000002]").unwrap();
        assert_eq!(homes.as_slice(), [J1, J2]);
    }
}
