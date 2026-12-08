//! The import tool against a tiny hand-made SDE and Wanderer file.

use std::path::PathBuf;
use std::time::Duration;

use polarized_core::{HoleType, HoleTypes, SystemId, TargetClass};
use polarized_sde::{Effect, EffectKind, Sde};
use polarized_sde_import::{generate, tripwire_disagreements};

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

fn wanderer() -> String {
    std::fs::read_to_string(fixtures().join("wanderer.json")).unwrap()
}

fn generated() -> Sde {
    let out = generate(&fixtures().join("sde"), &wanderer()).unwrap();
    Sde::parse(&out.text).unwrap()
}

fn hole(code: &str) -> HoleType {
    HoleType::parse(code).unwrap()
}

#[test]
fn running_twice_gives_byte_identical_output() {
    let a = generate(&fixtures().join("sde"), &wanderer()).unwrap();
    let b = generate(&fixtures().join("sde"), &wanderer()).unwrap();
    assert_eq!(a.text, b.text);
}

#[test]
fn sources_are_recorded() {
    let sde = generated();
    assert_eq!(sde.sources().sde_build, "3787317");
    assert_eq!(sde.sources().sde_release_date, "2026-12-07T11:06:46Z");
    assert_eq!(
        sde.sources().wanderer_commit,
        "e57b355cf400677bc3da2b1213eebede22fbada6"
    );
}

#[test]
fn class_comes_from_the_system_then_constellation_then_region() {
    let sde = generated();
    let class = |id| sde.system(SystemId(id)).unwrap().class;
    assert_eq!(class(31_000_001), Some(TargetClass::Wormhole(14)));
    assert_eq!(class(31_002_318), Some(TargetClass::Wormhole(5)));
    assert_eq!(class(31_000_005), Some(TargetClass::Thera));
    assert_eq!(class(30_000_142), Some(TargetClass::HighSec));
}

#[test]
fn abyssal_systems_are_left_out() {
    assert!(generated().system(SystemId(32_000_001)).is_none());
}

#[test]
fn statics_are_joined_on_system_id_not_name() {
    // Wanderer calls the Drifter system "Sentinel"; the SDE "Sentinel MZ".
    let sde = generated();
    let drifter = sde.system(SystemId(31_000_001)).unwrap();
    assert_eq!(drifter.name, "Sentinel MZ");
    assert_eq!(drifter.statics, [hole("G024")]);
}

#[test]
fn effects_come_from_the_effect_beacon() {
    let sde = generated();
    assert_eq!(
        sde.system(SystemId(31_002_318)).unwrap().effect,
        Some(Effect {
            kind: EffectKind::CataclysmicVariable,
            class: 5
        })
    );
    assert_eq!(sde.system(SystemId(31_000_005)).unwrap().effect, None);
}

#[test]
fn gates_come_from_stargates() {
    use polarized_core::GateGraph;
    let sde = generated();
    assert!(sde.are_gate_neighbours(SystemId(30_000_142), SystemId(30_000_144)));
    assert!(!sde.are_gate_neighbours(SystemId(30_000_142), SystemId(30_000_145)));
}

#[test]
fn hole_types_have_lifetime_mass_and_target() {
    let sde = generated();
    let h296 = sde.lookup(&hole("H296")).unwrap();
    assert_eq!(h296.lifetime, Duration::from_secs(24 * 3600));
    assert_eq!(h296.max_mass_kg, 3_300_000_000);
    assert_eq!(h296.max_jump_mass_kg, 2_000_000_000);
    assert_eq!(h296.target, Some(TargetClass::Wormhole(5)));
    assert!(sde.hole_type(&hole("K162")).unwrap().info.is_none());
}

#[test]
fn duplicate_hole_types_keep_the_lowest_type_id_and_qa_types_are_dropped() {
    let sde = generated();
    let c729 = sde.hole_type(&hole("C729")).unwrap();
    assert_eq!(c729.type_id, 56026);
    // C729's target class is -1 in the SDE: unknown.
    assert_eq!(c729.info.unwrap().target, None);
    assert!(sde.hole_type(&hole("A")).is_none());
}

#[test]
fn an_unknown_static_code_fails_the_import() {
    let bad = wanderer().replace("\"E175\"", "\"ZZ99\"");
    let err = generate(&fixtures().join("sde"), &bad).unwrap_err();
    assert!(err.to_string().contains("ZZ99"), "{err}");
}

#[test]
fn a_wanderer_system_missing_from_sde_j_space_fails_the_import() {
    let bad = wanderer().replace("31000005", "30000142");
    let err = generate(&fixtures().join("sde"), &bad).unwrap_err();
    assert!(err.to_string().contains("30000142"), "{err}");
}

#[test]
fn j_space_systems_without_wanderer_statics_are_warned_about() {
    let one = r#"[{"solarSystemID": 31002318, "statics": ["E175"], "systemName": "J111613"}]"#;
    let out = generate(&fixtures().join("sde"), one).unwrap();
    assert_eq!(out.warnings.len(), 2, "{:?}", out.warnings);
}

#[test]
fn tripwire_disagreements_are_listed() {
    let tripwire = std::fs::read_to_string(fixtures().join("tripwire.json")).unwrap();
    let diffs = tripwire_disagreements(&wanderer(), &tripwire).unwrap();
    // Thera differs; J111613 agrees; Tripwire doesn't know "Sentinel".
    assert_eq!(diffs.len(), 2, "{diffs:?}");
    assert!(diffs.iter().any(|d| d.contains("Thera")));
    assert!(diffs.iter().any(|d| d.contains("Sentinel")));
}

#[test]
fn ship_types_are_every_type_in_the_ship_category() {
    let sde = generated();
    assert_eq!(sde.ship_type_name(587), Some("Rifter"));
    assert_eq!(sde.ship_type_name(670), Some("Capsule"));
    // Not ships: a character type and a mineral.
    assert_eq!(sde.ship_type_name(3532), None);
    assert_eq!(sde.ship_type_name(34), None);
}
