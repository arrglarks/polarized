//! The import tool against a tiny hand-made SDE and Wanderer files.

use std::path::{Path, PathBuf};
use std::time::Duration;

use polarized_core::{HoleSpawns, HoleType, HoleTypes, SpawnClass, SystemId, TargetClass};
use polarized_sde::{Effect, EffectKind, Sde};
use polarized_sde_import::{Error, Generated, Wanderer, generate, tripwire_disagreements};

const POITOT: SystemId = SystemId(30_003_271);

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

fn read(name: &str) -> String {
    std::fs::read_to_string(fixtures().join("wanderer").join(name)).unwrap()
}

/// Wanderer's three files, as in the fixtures, for a test to change.
struct Files {
    systems: String,
    wormholes: String,
    triglavian: String,
}

impl Files {
    fn new() -> Self {
        Files {
            systems: read("wormholeSystems.json"),
            wormholes: read("wormholes.json"),
            triglavian: read("triglavianSystems.json"),
        }
    }

    fn generate(&self) -> Result<Generated, Error> {
        self.generate_from(&fixtures().join("sde"))
    }

    fn generate_from(&self, sde_dir: &Path) -> Result<Generated, Error> {
        generate(
            sde_dir,
            &Wanderer {
                systems: &self.systems,
                wormholes: &self.wormholes,
                triglavian: &self.triglavian,
            },
        )
    }
}

fn wanderer() -> String {
    read("wormholeSystems.json")
}

fn generated() -> Sde {
    Sde::parse(&Files::new().generate().unwrap().text).unwrap()
}

fn spawn(class: TargetClass) -> SpawnClass {
    SpawnClass {
        class,
        shattered_only: false,
    }
}

fn c(n: u8) -> SpawnClass {
    spawn(TargetClass::Wormhole(n))
}

fn generated_from(out: &Generated) -> Sde {
    Sde::parse(&out.text).unwrap()
}

fn hole(code: &str) -> HoleType {
    HoleType::parse(code).unwrap()
}

#[test]
fn running_twice_gives_byte_identical_output() {
    let a = Files::new().generate().unwrap();
    let b = Files::new().generate().unwrap();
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

fn named(sde: &Sde, name: &str) -> Vec<u32> {
    sde.systems_named(name).iter().map(|s| s.id.0).collect()
}

#[test]
fn system_names_come_in_all_eight_client_languages() {
    let sde = generated();
    for name in ["Jita", "吉他", "ジタ", "지타"] {
        assert_eq!(named(&sde, name), [30_000_142], "{name}");
    }
    // English, German, Spanish, Chinese, Japanese and Korean. The German one
    // has a no-break space in the SDE.
    for name in [
        "Sentinel MZ",
        "Wächter MZ",
        "Centinela MZ",
        "哨兵军事区",
        "センチネルMZ",
        "센티넬 MZ",
    ] {
        assert_eq!(named(&sde, name), [31_000_001], "{name}");
    }
    assert_eq!(named(&sde, "Théra"), [31_000_005]);
}

// The SDE gives Syndicate no class: not the region, nor anything in it.
#[test]
fn a_system_with_a_stargate_but_no_class_gets_one_from_its_security_status() {
    let sde = generated();
    let class = |id| sde.system(SystemId(id)).unwrap().class;
    // Both ends of the gate between them.
    assert_eq!(class(30_003_271), Some(TargetClass::NullSec));
    assert_eq!(class(30_003_274), Some(TargetClass::NullSec));

    for (security, expected) in [
        ("1.0", TargetClass::HighSec),
        ("0.45", TargetClass::HighSec),
        ("0.449999", TargetClass::LowSec),
        ("0.000001", TargetClass::LowSec),
        ("0.0", TargetClass::NullSec),
        ("-1.0", TargetClass::NullSec),
    ] {
        let out = generate_with_systems(
            "class-from-security",
            "\"securityStatus\": -0.019552",
            &format!("\"securityStatus\": {security}"),
        )
        .unwrap();
        let class = generated_from(&out).system(POITOT).unwrap().class;
        assert_eq!(class, Some(expected), "{security}");
    }
}

// Jove space.
#[test]
fn a_system_with_neither_a_class_nor_a_stargate_gets_no_class() {
    assert_eq!(
        generated().system(SystemId(30_000_326)).unwrap().class,
        None
    );
}

#[test]
fn a_class_in_the_sde_wins_over_the_security_status() {
    // Perimeter, high-sec by its region.
    let out = generate_with_systems(
        "class-over-security",
        "\"securityStatus\": 0.935",
        "\"securityStatus\": -0.5",
    )
    .unwrap();
    let perimeter = SystemId(30_000_144);
    assert_eq!(
        generated_from(&out).system(perimeter).unwrap().class,
        Some(TargetClass::HighSec)
    );

    // Class 11, which a few Jove systems with stargates have, is none we know.
    let out = generate_with_systems(
        "unknown-class-over-security",
        "\"securityStatus\": -0.019552",
        "\"securityStatus\": -0.019552, \"wormholeClassID\": 11",
    )
    .unwrap();
    assert_eq!(generated_from(&out).system(POITOT).unwrap().class, None);
}

/// The result of importing the fixtures with `from` replaced by `to` in the
/// systems table.
fn generate_with_systems(test: &str, from: &str, to: &str) -> Result<Generated, Error> {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(test);
    std::fs::create_dir_all(&dir).unwrap();
    for entry in std::fs::read_dir(fixtures().join("sde")).unwrap() {
        let entry = entry.unwrap();
        let mut table = std::fs::read_to_string(entry.path()).unwrap();
        if entry.file_name() == "mapSolarSystems.jsonl" {
            assert!(table.contains(from), "{from} is not in the fixture");
            table = table.replace(from, to);
        }
        std::fs::write(dir.join(entry.file_name()), table).unwrap();
    }
    Files::new().generate_from(&dir)
}

#[test]
fn a_system_without_a_name_in_one_of_the_languages_fails_the_import() {
    let err = generate_with_systems("no-korean", ", \"ko\": \"지타\"", "").unwrap_err();
    assert!(err.to_string().contains("`ko`"), "{err}");
    let err = generate_with_systems("empty-korean", "지타", "").unwrap_err();
    assert!(err.to_string().contains("unexpected text"), "{err}");
}

// The lookup would silently miss names in a language it doesn't know of.
#[test]
fn a_system_name_in_a_ninth_language_fails_the_import() {
    let err = generate_with_systems(
        "italian",
        "\"ja\": \"ジタ\"",
        "\"ja\": \"ジタ\", \"it\": \"Jita\"",
    )
    .unwrap_err();
    assert!(err.to_string().contains("`it`"), "{err}");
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

/// A hole type the SDE doesn't know is newer than this version of Polarized:
/// it is skipped with a warning until a new version handles it.
fn assert_skipped_with_a_warning(out: &Generated, code: &str) {
    assert!(
        out.warnings.iter().any(|w| w.contains(code)),
        "{:?}",
        out.warnings
    );
    assert!(!out.text.contains(code), "{code} reached the bundled data");
}

#[test]
fn a_static_the_sde_does_not_know_is_skipped_with_a_warning() {
    let mut files = Files::new();
    files.systems = files.systems.replace("\"E175\"", "\"ZZ99\"");
    let out = files.generate().unwrap();
    assert_skipped_with_a_warning(&out, "ZZ99");
}

#[test]
fn a_pochven_static_the_sde_does_not_know_is_skipped_with_a_warning() {
    let mut files = Files::new();
    files.triglavian = files.triglavian.replace("\"C729\"", "\"ZZ99\"");
    let out = files.generate().unwrap();
    assert_skipped_with_a_warning(&out, "ZZ99");
    assert!(
        generated_from(&out)
            .statics_of(SystemId(30_000_145))
            .is_empty()
    );
}

#[test]
fn a_wanderer_system_missing_from_sde_j_space_fails_the_import() {
    let mut files = Files::new();
    files.systems = files.systems.replace("31000005", "30000142");
    let err = files.generate().unwrap_err();
    assert!(err.to_string().contains("30000142"), "{err}");
}

#[test]
fn j_space_systems_without_wanderer_statics_are_warned_about() {
    let mut files = Files::new();
    files.systems =
        r#"[{"solarSystemID": 31002318, "statics": ["E175"], "systemName": "J111613"}]"#.into();
    let out = files.generate().unwrap();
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
fn types_in_every_category_that_can_die_have_names() {
    let sde = generated();
    for (id, name) in [
        (587, "Rifter"),
        (670, "Capsule"),
        (41030, "'Excavator' Mining Drone"),
        (33475, "Mobile Tractor Unit"),
        (16213, "Caldari Control Tower"),
        (32458, "Sovereignty Hub"),
        // Unpublished, but it dies all the same.
        (2233, "Customs Office"),
        (35832, "Astrahus"),
        (23055, "Templar I"),
    ] {
        assert_eq!(sde.type_name(id), Some(name));
    }
}

#[test]
fn of_the_npc_ships_only_dreadnoughts_have_names() {
    let sde = generated();
    assert_eq!(sde.type_name(45470), Some("♦ Chemosh"));
    // An NPC battleship leaves no killmail.
    assert_eq!(sde.type_name(43561), None);
}

#[test]
fn types_that_cannot_die_have_no_names() {
    let sde = generated();
    // A character type, a mineral, a structure's module and an unknown ID.
    for id in [3532, 34, 35894, 999_999] {
        assert_eq!(sde.type_name(id), None, "{id}");
    }
}

#[test]
fn hole_types_have_their_spawn_classes() {
    let sde = generated();
    assert_eq!(sde.spawn_classes(&hole("E175")), Some(vec![c(5)]));
    assert_eq!(
        sde.spawn_classes(&hole("F135")),
        Some(vec![c(2), c(3), c(4), c(5), c(6)])
    );
}

#[test]
fn every_spawn_token_maps_to_classes_and_jove_is_dropped() {
    let sde = generated();
    // H296's fixture tokens: c5, hs, ls, ns, thera, c13 and jove.
    assert_eq!(
        sde.spawn_classes(&hole("H296")),
        Some(vec![
            c(5),
            spawn(TargetClass::HighSec),
            spawn(TargetClass::LowSec),
            spawn(TargetClass::NullSec),
            spawn(TargetClass::Thera),
            c(13),
        ])
    );
    assert_eq!(
        sde.spawn_classes(&hole("C729")),
        Some(vec![spawn(TargetClass::Pochven)])
    );
    // G024's: c6, c5-shattered and drifter.
    let shattered_c5 = SpawnClass {
        class: TargetClass::Wormhole(5),
        shattered_only: true,
    };
    assert_eq!(
        sde.spawn_classes(&hole("G024")),
        Some(vec![shattered_c5, c(6), c(14), c(15), c(16), c(17), c(18)])
    );
}

#[test]
fn an_unknown_spawn_token_fails_the_import() {
    let mut files = Files::new();
    files.wormholes = files.wormholes.replace("\"c13\"", "\"c19\"");
    let err = files.generate().unwrap_err();
    assert!(err.to_string().contains("c19"), "{err}");
}

#[test]
fn a_wormhole_in_wanderers_spawn_data_the_sde_does_not_know_is_skipped_with_a_warning() {
    let mut files = Files::new();
    files.wormholes = files.wormholes.replace("\"E175\"", "\"ZZ99\"");
    let out = files.generate().unwrap();
    assert_skipped_with_a_warning(&out, "ZZ99");
}

#[test]
fn k162_and_types_wanderer_lacks_have_no_spawn_data() {
    let mut files = Files::new();
    files.wormholes = files
        .wormholes
        .lines()
        .filter(|line| !line.contains("\"F135\""))
        .collect();
    let out = files.generate().unwrap();
    assert!(
        out.warnings.iter().any(|w| w.contains("F135")),
        "{:?}",
        out.warnings
    );
    let sde = Sde::parse(&out.text).unwrap();
    assert_eq!(sde.spawn_classes(&hole("F135")), None);
    assert_eq!(sde.spawn_classes(&hole("K162")), None);
}

#[test]
fn pochven_statics_come_from_wanderers_triglavian_systems() {
    let sde = generated();
    // New Caldari stands in for a Pochven system in the fixtures.
    assert_eq!(sde.statics_of(SystemId(30_000_145)), [hole("C729")]);
    assert!(sde.statics_of(SystemId(30_000_144)).is_empty());
}

#[test]
fn a_triglavian_system_missing_from_the_sde_fails_the_import() {
    let mut files = Files::new();
    files.triglavian = files.triglavian.replace("30000145", "30000999");
    let err = files.generate().unwrap_err();
    assert!(err.to_string().contains("30000999"), "{err}");
}
