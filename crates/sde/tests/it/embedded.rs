//! Spot checks of the bundled data, and `core`'s rules running against it.

use std::time::Duration;

use polarized_core::{
    Connection, ConnectionId, GateGraph, HoleSpawns, HoleType, HoleTypes, LifeStatus, SigId,
    SpawnClass, SystemClasses, SystemId, TargetClass, Timestamp, Wormhole, estimate,
    should_map_jump,
};
use polarized_sde::{Effect, EffectKind, Sde};

const JITA: SystemId = SystemId(30_000_142);
const PERIMETER: SystemId = SystemId(30_000_144);
const AMARR: SystemId = SystemId(30_002_187);
const THERA: SystemId = SystemId(31_000_005);
const J111613: SystemId = SystemId(31_002_318);
const J105443: SystemId = SystemId(31_000_007);
const SENTINEL_MZ: SystemId = SystemId(31_000_001);
const KINO: SystemId = SystemId(30_001_372);
const TURNUR: SystemId = SystemId(30_002_086);

fn sde() -> &'static Sde {
    Sde::embedded()
}

fn hole(code: &str) -> HoleType {
    HoleType::parse(code).unwrap()
}

#[test]
fn the_embedded_data_loads_with_its_sources() {
    let sde = sde();
    assert!(sde.systems().len() > 8000);
    assert_eq!(
        sde.sources().wanderer_commit,
        "e57b355cf400677bc3da2b1213eebede22fbada6"
    );
    assert!(!sde.sources().sde_build.is_empty());
}

#[test]
fn a_j_space_system_has_its_class_statics_and_effect() {
    let j = sde().system(J111613).unwrap();
    assert_eq!(j.name, "J111613");
    assert_eq!(j.class, Some(TargetClass::Wormhole(5)));
    assert_eq!(j.statics, [hole("E175")]);
    assert_eq!(
        j.effect,
        Some(Effect {
            kind: EffectKind::CataclysmicVariable,
            class: 5
        })
    );

    let c1 = sde().system(J105443).unwrap();
    assert_eq!(c1.class, Some(TargetClass::Wormhole(1)));
    assert_eq!(c1.statics, [hole("Z060")]);
    assert_eq!(c1.effect, None);
}

#[test]
fn a_systems_class_is_what_wormholes_into_it_are_typed_by() {
    assert_eq!(sde().class_of(J111613), Some(TargetClass::Wormhole(5)));
    assert_eq!(sde().class_of(JITA), Some(TargetClass::HighSec));
    assert_eq!(sde().class_of(THERA), Some(TargetClass::Thera));
    assert_eq!(sde().class_of(SystemId(1)), None);
}

#[test]
fn systems_the_sde_gives_no_class_have_one_from_their_security_status() {
    let class = |name: &str| match sde().systems_named(name)[..] {
        [system] => system.class,
        ref other => panic!("{name}: {other:?}"),
    };
    assert_eq!(class("Poitot"), Some(TargetClass::NullSec));
    assert_eq!(class("Manifest"), Some(TargetClass::HighSec));
    assert_eq!(class("Zarzakh"), Some(TargetClass::NullSec));
    // Jove space: a system in each of its three regions, then one of the few
    // with stargates, whose class in the SDE is none we know.
    for name in ["WF-1LM", "PZP1-D", "2-NF2Z", "VM-QFU"] {
        assert_eq!(class(name), None, "{name}");
    }
}

#[test]
fn thera_resolves_by_id() {
    let thera = sde().system(THERA).unwrap();
    assert_eq!(thera.name, "Thera");
    assert_eq!(thera.class, Some(TargetClass::Thera));
    assert_eq!(thera.statics, [hole("E587"), hole("Q063"), hole("V898")]);
}

#[test]
fn a_renamed_drifter_system_resolves_by_id_with_its_statics() {
    let drifter = sde().system(SENTINEL_MZ).unwrap();
    assert_eq!(drifter.name, "Sentinel MZ");
    assert_eq!(drifter.class, Some(TargetClass::Wormhole(14)));
    assert_eq!(drifter.statics, [hole("D382")]);
}

#[test]
fn a_system_has_its_region() {
    let jita = sde().system(JITA).unwrap();
    assert_eq!(sde().region(jita.region).unwrap().name, "The Forge");
    assert_eq!(jita.class, Some(TargetClass::HighSec));
}

#[test]
fn gate_neighbours_are_adjacent_and_others_are_not() {
    assert!(sde().are_gate_neighbours(JITA, PERIMETER));
    assert!(sde().are_gate_neighbours(PERIMETER, JITA));
    assert!(!sde().are_gate_neighbours(JITA, AMARR));
    assert!(!sde().are_gate_neighbours(JITA, THERA));
}

#[test]
fn h296_has_its_lifetime_mass_and_target() {
    let h296 = sde().lookup(&hole("H296")).unwrap();
    assert_eq!(h296.lifetime, Duration::from_secs(24 * 3600));
    assert_eq!(h296.max_mass_kg, 3_300_000_000);
    assert_eq!(h296.max_jump_mass_kg, 2_000_000_000);
    assert_eq!(h296.target, Some(TargetClass::Wormhole(5)));
}

#[test]
fn the_longest_wormhole_lifetime_is_two_days() {
    assert_eq!(sde().longest_lifetime(), Duration::from_secs(48 * 3600));
}

#[test]
fn k162_is_a_known_type_with_no_lifetime_mass_or_target_of_its_own() {
    let k162 = sde().hole_type(&hole("K162")).unwrap();
    assert_eq!(k162.type_id, 30831);
    assert_eq!(k162.info, None);
    assert_eq!(sde().lookup(&hole("K162")), None);
}

fn spawns_in(classes: &[TargetClass]) -> Option<Vec<SpawnClass>> {
    Some(
        classes
            .iter()
            .map(|&class| SpawnClass {
                class,
                shattered_only: false,
            })
            .collect(),
    )
}

#[test]
fn hole_types_have_their_spawn_classes() {
    // H296 leads to and spawns in C5 only; D792 spawns in C5 and C6.
    assert_eq!(
        sde().spawn_classes(&hole("H296")),
        spawns_in(&[TargetClass::Wormhole(5)])
    );
    assert_eq!(
        sde().spawn_classes(&hole("D792")),
        spawns_in(&[TargetClass::Wormhole(5), TargetClass::Wormhole(6)])
    );
}

#[test]
fn shattered_only_spawn_classes_are_marked() {
    assert_eq!(
        sde().spawn_classes(&hole("U210")),
        Some(vec![
            SpawnClass {
                class: TargetClass::Wormhole(3),
                shattered_only: false,
            },
            SpawnClass {
                class: TargetClass::Wormhole(4),
                shattered_only: true,
            },
            SpawnClass {
                class: TargetClass::Wormhole(5),
                shattered_only: true,
            },
        ])
    );
}

#[test]
fn types_the_sources_lack_have_no_spawn_data() {
    assert_eq!(sde().spawn_classes(&hole("O753")), None);
    assert_eq!(sde().spawn_classes(&hole("R327")), None);
    assert_eq!(sde().spawn_classes(&hole("K162")), None);
    assert!(sde().hole_type(&hole("O753")).is_some());
}

#[test]
fn nothing_is_hard_coded_over_the_sde() {
    let target = |code| sde().lookup(&hole(code)).unwrap().target;
    assert_eq!(target("J377"), Some(TargetClass::LowSec));
    assert_eq!(target("J492"), Some(TargetClass::LowSec));
    assert_eq!(target("C729"), None);
    assert!(sde().statics_of(TURNUR).is_empty());
}

#[test]
fn a_pochven_system_has_its_statics() {
    assert_eq!(sde().class_of(KINO), Some(TargetClass::Pochven));
    assert_eq!(sde().statics_of(KINO), [hole("C729")]);
}

#[test]
fn every_hole_type_is_listed() {
    let codes = sde().hole_type_codes();
    assert!(codes.contains(&hole("K162")));
    assert!(codes.contains(&hole("H296")));
    assert!(codes.len() > 90);
}

#[test]
fn should_map_jump_works_against_the_real_gate_graph() {
    assert!(!should_map_jump(JITA, PERIMETER, sde()));
    assert!(should_map_jump(JITA, AMARR, sde()), "not gate neighbours");
    assert!(should_map_jump(JITA, THERA, sde()));
    assert!(should_map_jump(J111613, J105443, sde()));
}

fn at(hours: i64) -> Timestamp {
    Timestamp::from_unix_millis(1_800_000_000_000 + hours * 3_600_000)
}

#[test]
fn estimates_use_the_real_hole_types() {
    let mut connection = Connection {
        id: ConnectionId::new(J111613, J105443).unwrap(),
        low_wormhole: Wormhole {
            sig_id: Some(SigId::parse("ABC-123").unwrap()),
            hole_type: Some(hole("K162")),
        },
        high_wormhole: Wormhole {
            sig_id: None,
            hole_type: Some(hole("H296")),
        },
        first_seen: at(0),
        eol: None,
        mass: None,
        size: None,
        collapsed: None,
        removed_at: None,
        source: None,
        source_dismissed_at: None,
        source_off_at: None,
        markers: Default::default(),
        source_eol_at: None,
    };

    let e = estimate(&connection, sde(), at(1)).unwrap();
    assert_eq!(e.status, LifeStatus::Fresh);
    assert_eq!(e.eol4h_at, at(20));
    assert_eq!(e.eol1h_at, at(23));
    assert_eq!(e.expires_at, at(24));

    // A lone K162 gives nothing to go on.
    connection.high_wormhole.hole_type = None;
    assert_eq!(estimate(&connection, sde(), at(1)), None);
}

#[test]
fn name_search_finds_a_system_from_a_short_prefix() {
    let first = |prefix| sde().search(prefix).next().map(|s| s.name.as_str());
    assert_eq!(first("jit"), Some("Jita"));
    assert_eq!(first("THER"), Some("Thera"));
    assert_eq!(first("j11161"), Some("J111613"));
    assert_eq!(first("sentinel"), Some("Sentinel MZ"));
    assert!(sde().search("zzzz").next().is_none());
}

fn named(name: &str) -> Vec<SystemId> {
    sde().systems_named(name).iter().map(|s| s.id).collect()
}

// R7: whatever language the name is in.
#[test]
fn a_system_is_found_by_its_name_in_any_client_language() {
    for name in ["Jita", "吉他", "ジタ", "지타"] {
        assert_eq!(named(name), [JITA], "{name}");
    }
    // New Eden, whose Spanish name is translated too.
    for name in ["New Eden", "Nuevo Edén", "新伊甸", "ニューエデン", "뉴에덴"] {
        assert_eq!(named(name), [SystemId(30_005_286)], "{name}");
    }
    assert_eq!(named("Théra"), [THERA]);
    assert_eq!(named("J111613"), [J111613]);
}

// S4: one J-code differs in Japanese, and one German name has a no-break space.
#[test]
fn odd_translations_give_the_right_system() {
    let [system] = sde().systems_named("J140208")[..] else {
        panic!("not one system");
    };
    assert_eq!(system.name, "J170376");
    assert_eq!(named("Wächter MZ"), [SENTINEL_MZ]);
    assert_eq!(named("Wächter\u{a0}MZ"), [SENTINEL_MZ]);
}

// S6: such a name can't be used, so the lookup mustn't pick one.
#[test]
fn a_name_several_systems_share_gives_them_all() {
    let names = |name| {
        sde()
            .systems_named(name)
            .iter()
            .map(|s| s.name.as_str())
            .collect::<Vec<_>>()
    };
    assert_eq!(names("ラー"), ["Raa", "Laah"]);
    assert_eq!(named("베이").len(), 3);
}

#[test]
fn an_unknown_name_gives_no_system() {
    for name in ["Unknown", "Jit", "jita", "Jita ", ""] {
        assert!(named(name).is_empty(), "{name:?}");
    }
}

#[test]
fn types_that_can_die_have_their_names() {
    assert_eq!(sde().type_name(587), Some("Rifter"));
    assert_eq!(sde().type_name(670), Some("Capsule"));
    assert_eq!(sde().type_name(35832), Some("Astrahus"));
    assert_eq!(sde().type_name(33475), Some("Mobile Tractor Unit"));
    // A mineral, and an ID nothing has.
    assert_eq!(sde().type_name(34), None);
    assert_eq!(sde().type_name(u32::MAX), None);
}
