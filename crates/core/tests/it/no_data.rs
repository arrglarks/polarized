//! Static data for tests that don't depend on any.

use std::time::Duration;

use polarized_core::{
    HoleSpawns, HoleType, HoleTypeInfo, HoleTypes, SpawnClass, SystemClasses, SystemId, TargetClass,
};

/// Static data that knows no hole type and no class. So every unknown system
/// may be the one a jump went through, and a connection without an end-of-life
/// report is dead 48 h after it was first seen.
pub struct NoData;

impl HoleTypes for NoData {
    fn lookup(&self, _: &HoleType) -> Option<HoleTypeInfo> {
        None
    }

    fn longest_lifetime(&self) -> Duration {
        Duration::from_secs(48 * 3600)
    }
}

impl HoleSpawns for NoData {
    fn hole_type_codes(&self) -> Vec<HoleType> {
        Vec::new()
    }

    fn spawn_classes(&self, _: &HoleType) -> Option<Vec<SpawnClass>> {
        None
    }

    fn statics_of(&self, _: SystemId) -> Vec<HoleType> {
        Vec::new()
    }
}

impl SystemClasses for NoData {
    fn class_of(&self, _: SystemId) -> Option<TargetClass> {
        None
    }
}
