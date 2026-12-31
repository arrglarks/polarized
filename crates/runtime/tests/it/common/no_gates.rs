//! Static data for tests that don't depend on any.

use std::time::Duration;

use polarized_core::{
    GateGraph, HoleSpawns, HoleType, HoleTypeInfo, HoleTypes, SpawnClass, SystemClasses, SystemId,
    TargetClass,
};

/// No stargates, no known classes and no known hole types: every jump is
/// through a wormhole.
pub struct NoGates;

impl GateGraph for NoGates {
    fn gate_neighbours(&self, _: SystemId) -> impl Iterator<Item = SystemId> {
        std::iter::empty()
    }
}

impl SystemClasses for NoGates {
    fn class_of(&self, _: SystemId) -> Option<TargetClass> {
        None
    }
}

impl HoleSpawns for NoGates {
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

impl HoleTypes for NoGates {
    fn lookup(&self, _: &HoleType) -> Option<HoleTypeInfo> {
        None
    }

    fn longest_lifetime(&self) -> Duration {
        Duration::from_secs(48 * 3600)
    }
}
