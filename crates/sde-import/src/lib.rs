//! Generates `polarized-sde`'s bundled data (`crates/sde/data/static.tsv`)
//! from CCP's Static Data Export and three of Wanderer's files.
//!
//! Everything comes from the SDE except per-system statics and hole type
//! spawn classes, which come from Wanderer at [`WANDERER_COMMIT`]:
//! `wormholeSystems.json` (J-space statics), `triglavianSystems.json`
//! (Pochven statics) and `wormholes.json` (spawn classes). Statics are joined
//! on solar system ID (never name: the Drifter systems were renamed).
//! A k-space system with stargates that the SDE gives no class gets one from
//! its security status. Wanderer's type-level static/wandering flag is not
//! imported. Output is sorted throughout, so the same inputs always give
//! byte-identical output.
//!
//! Inputs are untrusted: anything unexpected fails the import rather than
//! being shipped. The one exception is a hole type Wanderer names that the SDE
//! doesn't know: it is newer than this version of Polarized, so it is skipped
//! with a warning until a new version handles it.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::{self, Write as _};
use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::Path;

use polarized_core::{Security, Space, SpawnClass, SystemId, TargetClass, classify};
use polarized_sde::{EffectKind, Sde, class_from_id, class_id, spawn_class_code};
use serde::Deserialize;
use serde::de::DeserializeOwned;

/// The Wanderer commit whose files the data is built from.
pub const WANDERER_COMMIT: &str = "e57b355cf400677bc3da2b1213eebede22fbada6";

/// The Wanderer files the data is built from, in `priv/repo/data`.
pub const WANDERER_FILES: [&str; 3] = [
    "wormholeSystems.json",
    "triglavianSystems.json",
    "wormholes.json",
];

/// Where to download Wanderer's file `name` at [`WANDERER_COMMIT`].
pub fn wanderer_url(name: &str) -> String {
    format!(
        "https://raw.githubusercontent.com/wanderer-industries/wanderer/{WANDERER_COMMIT}/priv/repo/data/{name}"
    )
}

/// The contents of Wanderer's files at [`WANDERER_COMMIT`].
#[derive(Debug, Clone, Copy)]
pub struct Wanderer<'a> {
    /// `wormholeSystems.json`: statics of J-space systems.
    pub systems: &'a str,
    /// `wormholes.json`: each hole type's spawn classes.
    pub wormholes: &'a str,
    /// `triglavianSystems.json`: statics of Pochven systems.
    pub triglavian: &'a str,
}

/// The SDE's wormhole group.
const WORMHOLE_GROUP: u32 = 988;
/// The SDE's group of system effect beacons.
const EFFECT_BEACON_GROUP: u32 = 920;
/// The SDE's categories whose types can be a kill's victim, as found in EVE
/// Ref's archived killmails from 2012 to 2026. Infantry (DUST 514) is left
/// out: that game closed in 2016. A category is taken whole, unpublished
/// types too, since customs offices are unpublished.
const KILLABLE_CATEGORIES: [u32; 8] = [
    6,  // Ship, capsules included
    18, // Drone: Excavators
    22, // Deployable
    23, // Starbase: control towers and their modules
    40, // Sovereignty Structures
    46, // Orbitals: customs offices and skyhooks
    65, // Structure
    87, // Fighter
];
/// The one group of NPCs that leaves killmails: `♦ Dreadnought`.
const NPC_DREADNOUGHT_GROUP: u32 = 1880;
const ATTR_TARGET_CLASS: u32 = 1381;
const ATTR_LIFETIME_MINUTES: u32 = 1382;
const ATTR_MAX_MASS: u32 = 1383;
const ATTR_JUMP_MASS: u32 = 1385;
/// Shipped systems: k-space and J-space. Abyssal and other pockets are left
/// out.
const SYSTEM_IDS: std::ops::Range<u32> = 30_000_000..32_000_000;
const J_SPACE_IDS: std::ops::Range<u32> = 31_000_000..32_000_000;

/// Why the import failed.
#[derive(Debug)]
pub struct Error(String);

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Error {}

fn fail<T>(message: impl Into<String>) -> Result<T, Error> {
    Err(Error(message.into()))
}

/// Inserts Wanderer's entry for `what` `key`, failing when Wanderer lists
/// it twice.
fn insert_once<K: Ord + std::fmt::Display, V>(
    map: &mut BTreeMap<K, V>,
    key: K,
    value: V,
    what: &str,
) -> Result<(), Error> {
    if map.contains_key(&key) {
        return fail(format!("Wanderer lists {what} {key} twice"));
    }
    map.insert(key, value);
    Ok(())
}

/// The generated data, plus anything odd worth a developer's attention.
#[derive(Debug)]
pub struct Generated {
    pub text: String,
    pub warnings: Vec<String>,
}

/// Generates the data file from an extracted SDE (JSONL tables in `sde_dir`)
/// and the contents of Wanderer's files.
pub fn generate(sde_dir: &Path, wanderer: &Wanderer) -> Result<Generated, Error> {
    let mut warnings = Vec::new();
    let info: SdeInfo = read_table(sde_dir, "_sde")?
        .into_iter()
        .next()
        .ok_or_else(|| Error("_sde.jsonl is empty".into()))?;

    let killable_groups: BTreeSet<u32> = read_table::<GroupRow>(sde_dir, "groups")?
        .into_iter()
        .filter(|g| KILLABLE_CATEGORIES.contains(&g.category) || g.id == NPC_DREADNOUGHT_GROUP)
        .map(|g| g.id)
        .collect();
    // Only wormholes, effect beacons and what can die are needed from the big
    // types table.
    let mut types = Vec::new();
    let mut killable = BTreeMap::new();
    for_each_row::<TypeRow>(sde_dir, "types", |row| {
        if row.group == Some(WORMHOLE_GROUP) || row.group == Some(EFFECT_BEACON_GROUP) {
            types.push(row);
        } else if let (Some(group), Some(name)) = (row.group, &row.name)
            && killable_groups.contains(&group)
        {
            killable.insert(row.id, clean(&name.en)?.to_owned());
        }
        Ok(())
    })?;
    let holes = hole_types(sde_dir, &types, &mut warnings)?;
    let regions: BTreeMap<u32, RegionRow> = read_table::<RegionRow>(sde_dir, "mapRegions")?
        .into_iter()
        .map(|r| (r.id, r))
        .collect();
    let constellations: BTreeMap<u32, ConstellationRow> =
        read_table::<ConstellationRow>(sde_dir, "mapConstellations")?
            .into_iter()
            .map(|c| (c.id, c))
            .collect();
    let systems: BTreeMap<u32, SystemRow> = read_table::<SystemRow>(sde_dir, "mapSolarSystems")?
        .into_iter()
        .filter(|s| SYSTEM_IDS.contains(&s.id))
        .map(|s| (s.id, s))
        .collect();

    let mut gates: BTreeMap<u32, BTreeSet<u32>> = BTreeMap::new();
    let mut with_stargates = BTreeSet::new();
    for gate in read_table::<StargateRow>(sde_dir, "mapStargates")? {
        let (a, b) = (gate.system, gate.destination.system);
        if !systems.contains_key(&a) || !systems.contains_key(&b) || a == b {
            return fail(format!("stargate between unknown systems {a} and {b}"));
        }
        gates.entry(a.min(b)).or_default().insert(a.max(b));
        with_stargates.extend([a, b]);
    }

    let effects = effects(sde_dir, &types, &systems)?;
    let mut statics = wanderer_statics(wanderer.systems, &systems, &holes, &mut warnings)?;
    for (id, codes) in pochven_statics(wanderer.triglavian, &systems, &holes, &mut warnings)? {
        insert_once(&mut statics, id, codes, "system")?;
    }
    let spawns = spawn_classes(wanderer.wormholes, &holes, &mut warnings)?;
    for id in systems.keys().filter(|id| J_SPACE_IDS.contains(id)) {
        if !statics.contains_key(id) {
            warnings.push(format!(
                "J-space system {id} has no entry in Wanderer's data"
            ));
        }
    }

    let mut out = String::new();
    out.push_str("# Generated by polarized-sde-import. Do not edit; see crates/sde-import.\n");
    out.push_str("# Data: CCP's EVE Online SDE and Wanderer (MIT); see THIRD_PARTY_NOTICES.\n");
    out.push_str("polarized-sde\t3\n");
    writeln!(
        out,
        "source\tsde\t{}\t{}",
        info.build_number,
        clean(&info.release_date)?
    )
    .unwrap();
    writeln!(out, "source\twanderer\t{WANDERER_COMMIT}").unwrap();
    for (code, hole) in &holes {
        let spawn = spawns
            .get(code)
            .map(|s| {
                s.iter()
                    .map(|&c| spawn_class_code(c))
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .unwrap_or_default();
        match &hole.attrs {
            None => writeln!(out, "h\t{code}\t{}\t\t\t\t\t{spawn}", hole.type_id),
            Some(a) => writeln!(
                out,
                "h\t{code}\t{}\t{}\t{}\t{}\t{}\t{spawn}",
                hole.type_id,
                a.lifetime_minutes,
                a.max_mass,
                a.jump_mass,
                a.target.map(|t| t.to_string()).unwrap_or_default()
            ),
        }
        .unwrap();
    }

    for (id, name) in &killable {
        writeln!(out, "t\t{id}\t{name}").unwrap();
    }

    let mut by_region: BTreeMap<u32, Vec<&SystemRow>> = BTreeMap::new();
    for system in systems.values() {
        by_region.entry(system.region).or_default().push(system);
    }
    for (region_id, members) in by_region {
        let region = regions
            .get(&region_id)
            .ok_or_else(|| Error(format!("region {region_id} not in mapRegions")))?;
        writeln!(out, "r\t{region_id}\t{}", clean(&region.name.en)?).unwrap();
        for s in members {
            let constellation = constellations.get(&s.constellation).ok_or_else(|| {
                Error(format!(
                    "constellation {} not in mapConstellations",
                    s.constellation
                ))
            })?;
            let security = s
                .security
                .ok_or_else(|| Error(format!("system {} has no security status", s.id)))?;
            let class = s
                .class
                .or(constellation.class)
                .or(region.class)
                .or_else(|| {
                    let k_space = classify(SystemId(s.id)) == Space::KSpace;
                    (k_space && with_stargates.contains(&s.id))
                        .then(|| class_id(class_by_security(security)))
                });
            let join = |set: Option<&BTreeSet<String>>| {
                set.map(|s| s.iter().cloned().collect::<Vec<_>>().join(" "))
                    .unwrap_or_default()
            };
            let neighbours = gates
                .get(&s.id)
                .map(|n| n.iter().map(u32::to_string).collect::<Vec<_>>().join(" "))
                .unwrap_or_default();
            writeln!(
                out,
                "s\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
                s.id,
                clean(&s.name.en)?,
                security,
                class.map(|c| c.to_string()).unwrap_or_default(),
                effects.get(&s.id).map(String::as_str).unwrap_or_default(),
                join(statics.get(&s.id)),
                neighbours,
                s.name.translations()?
            )
            .unwrap();
        }
    }

    // What we write must load.
    Sde::parse(&out).map_err(|e| Error(format!("generated data doesn't load: {e}")))?;
    Ok(Generated {
        text: out,
        warnings,
    })
}

/// The class of a k-space system the SDE gives none (#606), from its unrounded
/// security status. The same limits give the SDE's own class for every high-,
/// low- and null-sec system that has one.
fn class_by_security(security: f64) -> TargetClass {
    match Security::of(Some(security)) {
        Security::High => TargetClass::HighSec,
        Security::Low => TargetClass::LowSec,
        Security::Null => TargetClass::NullSec,
    }
}

/// Compares Wanderer's statics with Tripwire's `statics.json` (keyed by
/// system name) and describes each system where they differ. For the
/// developer only: Tripwire's data is never shipped.
pub fn tripwire_disagreements(
    wanderer_json: &str,
    tripwire_json: &str,
) -> Result<Vec<String>, Error> {
    let wanderer: Vec<WandererSystem> =
        serde_json::from_str(wanderer_json).map_err(|e| Error(format!("Wanderer data: {e}")))?;
    let tripwire: BTreeMap<String, Vec<String>> =
        serde_json::from_str(tripwire_json).map_err(|e| Error(format!("Tripwire data: {e}")))?;
    let mut diffs = Vec::new();
    let mut wanderer = wanderer;
    wanderer.sort_by_key(|w| w.id);
    for w in wanderer {
        let ours: BTreeSet<&String> = w.statics.iter().collect();
        match tripwire.get(&w.name) {
            None => diffs.push(format!("{} ({}): not in Tripwire", w.name, w.id)),
            Some(theirs) => {
                let theirs: BTreeSet<&String> = theirs.iter().collect();
                if ours != theirs {
                    diffs.push(format!(
                        "{} ({}): Wanderer {:?}, Tripwire {:?}",
                        w.name, w.id, ours, theirs
                    ));
                }
            }
        }
    }
    Ok(diffs)
}

struct Hole {
    type_id: u32,
    /// `None` for K162.
    attrs: Option<HoleAttrs>,
}

#[derive(PartialEq)]
struct HoleAttrs {
    lifetime_minutes: u64,
    max_mass: u64,
    jump_mass: u64,
    /// `None` where the SDE says -1 (C729).
    target: Option<i32>,
}

/// Wormhole types by code, from the SDE's wormhole group. QA types are
/// dropped, and where CCP has duplicates of a code the lowest type ID wins.
fn hole_types(
    sde_dir: &Path,
    types: &[TypeRow],
    warnings: &mut Vec<String>,
) -> Result<BTreeMap<String, Hole>, Error> {
    let mut by_code: BTreeMap<String, Vec<u32>> = BTreeMap::new();
    for row in types {
        if row.group != Some(WORMHOLE_GROUP) {
            continue;
        }
        let Some(name) = &row.name else { continue };
        let Some(code) = name.en.strip_prefix("Wormhole ") else {
            continue;
        };
        if is_hole_code(code) {
            by_code.entry(code.to_owned()).or_default().push(row.id);
        } else {
            return fail(format!("wormhole type {} has an odd code {code:?}", row.id));
        }
    }
    let wanted: BTreeSet<u32> = by_code.values().flatten().copied().collect();
    let mut dogma: BTreeMap<u32, BTreeMap<u32, f64>> = BTreeMap::new();
    for_each_row::<DogmaRow>(sde_dir, "typeDogma", |row| {
        if wanted.contains(&row.id) {
            dogma.insert(
                row.id,
                row.attributes
                    .into_iter()
                    .map(|a| (a.id, a.value))
                    .collect(),
            );
        }
        Ok(())
    })?;

    let mut holes = BTreeMap::new();
    for (code, mut ids) in by_code {
        ids.sort_unstable();
        let attrs_of = |id: u32| hole_attrs(&code, dogma.get(&id));
        let attrs = attrs_of(ids[0])?;
        for &other in &ids[1..] {
            if attrs_of(other)? != attrs {
                warnings.push(format!(
                    "{code}: type {other} differs from type {}; using {}",
                    ids[0], ids[0]
                ));
            }
        }
        if attrs.is_none() && code != "K162" {
            return fail(format!("wormhole {code} has no lifetime or mass"));
        }
        holes.insert(
            code,
            Hole {
                type_id: ids[0],
                attrs,
            },
        );
    }
    Ok(holes)
}

fn hole_attrs(code: &str, attrs: Option<&BTreeMap<u32, f64>>) -> Result<Option<HoleAttrs>, Error> {
    let Some(attrs) = attrs.filter(|a| a.contains_key(&ATTR_LIFETIME_MINUTES)) else {
        return Ok(None);
    };
    let whole = |attr: u32| -> Result<u64, Error> {
        match attrs.get(&attr) {
            Some(&v) if v >= 0.0 && v.fract() == 0.0 && v < 1e15 => Ok(v as u64),
            other => fail(format!(
                "{code}: attribute {attr} is {other:?}, not a whole number"
            )),
        }
    };
    let target = match attrs.get(&ATTR_TARGET_CLASS) {
        Some(&-1.0) => None,
        Some(&v) if v > 0.0 && v < 100.0 && v.fract() == 0.0 => Some(v as i32),
        other => return fail(format!("{code}: target class is {other:?}")),
    };
    Ok(Some(HoleAttrs {
        lifetime_minutes: whole(ATTR_LIFETIME_MINUTES)?,
        max_mass: whole(ATTR_MAX_MASS)?,
        jump_mass: whole(ATTR_JUMP_MASS)?,
        target,
    }))
}

fn is_hole_code(code: &str) -> bool {
    (1..=8).contains(&code.len())
        && code
            .bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
}

/// Each system's effect as `kind:class`, from the effect beacon of its
/// secondary sun (`Class 3 Pulsar Effects`), not from the star type.
fn effects(
    sde_dir: &Path,
    types: &[TypeRow],
    systems: &BTreeMap<u32, SystemRow>,
) -> Result<BTreeMap<u32, String>, Error> {
    let suns = read_table::<SecondarySunRow>(sde_dir, "mapSecondarySuns")?;
    let beacon_ids: BTreeSet<u32> = suns.iter().map(|s| s.beacon).collect();
    let mut beacons = BTreeMap::new();
    for row in types {
        if let (true, Some(name)) = (beacon_ids.contains(&row.id), &row.name) {
            beacons.insert(row.id, beacon_effect(&name.en)?);
        }
    }
    let mut effects = BTreeMap::new();
    for sun in suns {
        if !systems.contains_key(&sun.system) {
            return fail(format!("secondary sun in unknown system {}", sun.system));
        }
        let effect = beacons
            .get(&sun.beacon)
            .ok_or_else(|| Error(format!("effect beacon {} not in types", sun.beacon)))?;
        if effects.insert(sun.system, effect.clone()).is_some() {
            return fail(format!("system {} has two effects", sun.system));
        }
    }
    Ok(effects)
}

fn beacon_effect(name: &str) -> Result<String, Error> {
    let parsed = name
        .strip_prefix("Class ")
        .and_then(|rest| rest.split_once(' '))
        .and_then(|(class, rest)| {
            let class: u8 = class.parse().ok().filter(|c| (1..=6).contains(c))?;
            let kind = match rest.strip_suffix(" Effects")? {
                "Black Hole" => EffectKind::BlackHole,
                "Cataclysmic Variable" => EffectKind::CataclysmicVariable,
                "Magnetar" => EffectKind::Magnetar,
                "Pulsar" => EffectKind::Pulsar,
                "Red Giant" => EffectKind::RedGiant,
                "Wolf Rayet" => EffectKind::WolfRayet,
                _ => return None,
            };
            Some(format!("{}:{class}", kind.code()))
        });
    parsed.ok_or_else(|| Error(format!("unrecognised effect beacon {name:?}")))
}

/// Wanderer's statics by system ID, each code checked against the SDE.
fn wanderer_statics(
    wanderer_json: &str,
    systems: &BTreeMap<u32, SystemRow>,
    holes: &BTreeMap<String, Hole>,
    warnings: &mut Vec<String>,
) -> Result<BTreeMap<u32, BTreeSet<String>>, Error> {
    let rows: Vec<WandererSystem> =
        serde_json::from_str(wanderer_json).map_err(|e| Error(format!("Wanderer data: {e}")))?;
    let mut statics = BTreeMap::new();
    for row in rows {
        if !J_SPACE_IDS.contains(&row.id) || !systems.contains_key(&row.id) {
            return fail(format!(
                "Wanderer system {} ({}) is not an SDE J-space system",
                row.id, row.name
            ));
        }
        let codes = statics_codes(row.id, row.statics, holes, warnings)?;
        insert_once(&mut statics, row.id, codes, "system")?;
    }
    Ok(statics)
}

/// A system's statics, checked against the SDE. A `K162` is never a static,
/// so it fails the import; a code the SDE doesn't know is skipped.
fn statics_codes(
    system: u32,
    codes: Vec<String>,
    holes: &BTreeMap<String, Hole>,
    warnings: &mut Vec<String>,
) -> Result<BTreeSet<String>, Error> {
    let mut known = BTreeSet::new();
    for code in codes {
        if code == "K162" {
            return fail(format!("Wanderer lists K162 as a static of {system}"));
        }
        if known_to_sde(&code, holes, warnings) {
            known.insert(code);
        }
    }
    Ok(known)
}

/// Whether the SDE knows a hole type Wanderer names. One it doesn't is newer
/// than this version of Polarized: it is skipped with a warning, and stays out
/// of the bundled data until a new version handles it.
fn known_to_sde(code: &str, holes: &BTreeMap<String, Hole>, warnings: &mut Vec<String>) -> bool {
    let known = holes.contains_key(code);
    if !known {
        warnings.push(format!(
            "Wanderer names {code:?}, which is not an SDE wormhole: skipped"
        ));
    }
    known
}

/// Pochven's statics by system ID, from Wanderer's `triglavianSystems.json`.
/// It also lists former invasion systems, with no statics: they are left out.
fn pochven_statics(
    triglavian_json: &str,
    systems: &BTreeMap<u32, SystemRow>,
    holes: &BTreeMap<String, Hole>,
    warnings: &mut Vec<String>,
) -> Result<BTreeMap<u32, BTreeSet<String>>, Error> {
    let rows: Vec<TriglavianSystem> = serde_json::from_str(triglavian_json)
        .map_err(|e| Error(format!("Wanderer Triglavian data: {e}")))?;
    let mut statics = BTreeMap::new();
    for row in rows.into_iter().filter(|r| !r.statics.is_empty()) {
        if !systems.contains_key(&row.id) {
            return fail(format!(
                "Wanderer Triglavian system {} ({}) is not an SDE system",
                row.id, row.name
            ));
        }
        let codes = statics_codes(row.id, row.statics, holes, warnings)?;
        insert_once(&mut statics, row.id, codes, "system")?;
    }
    Ok(statics)
}

/// Each hole type's spawn classes, from Wanderer's `wormholes.json`, sorted.
/// A type with none (K162) is left out, and so is a type Wanderer lacks, with
/// a warning: either way the data file says "no spawn data".
fn spawn_classes(
    wormholes_json: &str,
    holes: &BTreeMap<String, Hole>,
    warnings: &mut Vec<String>,
) -> Result<BTreeMap<String, Vec<SpawnClass>>, Error> {
    let rows: Vec<WandererHole> = serde_json::from_str(wormholes_json)
        .map_err(|e| Error(format!("Wanderer wormhole data: {e}")))?;
    let mut spawns = BTreeMap::new();
    for row in rows {
        if !known_to_sde(&row.name, holes, warnings) {
            continue;
        }
        let mut classes = BTreeMap::new();
        for token in &row.src {
            for class in spawn_token(token)
                .ok_or_else(|| Error(format!("{}: unknown spawn class {token:?}", row.name)))?
            {
                classes.insert((class_id(class.class), class.shattered_only), class);
            }
        }
        let classes: Vec<SpawnClass> = classes.into_values().collect();
        insert_once(&mut spawns, row.name, classes, "wormhole")?;
    }
    for code in holes.keys() {
        if !spawns.contains_key(code) {
            warnings.push(format!(
                "{code} is not in Wanderer's wormholes: no spawn data"
            ));
        }
    }
    spawns.retain(|_, classes| !classes.is_empty());
    Ok(spawns)
}

/// The classes a Wanderer `src` token stands for, or `None` for an unknown
/// token. `jove` stands for none: Wanderer matches it to no system.
fn spawn_token(token: &str) -> Option<Vec<SpawnClass>> {
    let plain = |id: i32| SpawnClass {
        class: class_from_id(id).expect("a known class ID"),
        shattered_only: false,
    };
    let ids: Vec<i32> = match token {
        "jove" => vec![],
        "hs" => vec![7],
        "ls" => vec![8],
        "ns" => vec![9],
        "thera" => vec![12],
        "c13" => vec![13],
        "drifter" => (14..=18).collect(),
        "pochven" => vec![25],
        _ => {
            let (n, shattered_only) = match token.strip_suffix("-shattered") {
                Some(n) => (n, true),
                None => (token, false),
            };
            let n: u8 = n.strip_prefix('c')?.parse().ok()?;
            if !(1..=6).contains(&n) {
                return None;
            }
            return Some(vec![SpawnClass {
                class: TargetClass::Wormhole(n),
                shattered_only,
            }]);
        }
    };
    Some(ids.into_iter().map(plain).collect())
}

/// Text that is safe to write as a field: no tabs or line breaks.
fn clean(text: &str) -> Result<&str, Error> {
    if text.is_empty() || text.contains(['\t', '\n', '\r']) || text.trim() != text {
        fail(format!("unexpected text {text:?} in source data"))
    } else {
        Ok(text)
    }
}

fn read_table<T: DeserializeOwned>(dir: &Path, table: &str) -> Result<Vec<T>, Error> {
    let mut rows = Vec::new();
    for_each_row(dir, table, |row| {
        rows.push(row);
        Ok(())
    })?;
    Ok(rows)
}

/// Calls `f` with each row of an SDE JSONL table, without holding them all.
fn for_each_row<T: DeserializeOwned>(
    dir: &Path,
    table: &str,
    mut f: impl FnMut(T) -> Result<(), Error>,
) -> Result<(), Error> {
    let path = dir.join(format!("{table}.jsonl"));
    let file = File::open(&path).map_err(|e| Error(format!("{}: {e}", path.display())))?;
    for (n, line) in BufReader::new(file).lines().enumerate() {
        let line = line.map_err(|e| Error(format!("{}: {e}", path.display())))?;
        if line.trim().is_empty() {
            continue;
        }
        let row = serde_json::from_str(&line)
            .map_err(|e| Error(format!("{}:{}: {e}", path.display(), n + 1)))?;
        f(row)?;
    }
    Ok(())
}

#[derive(Deserialize)]
struct SdeInfo {
    #[serde(rename = "buildNumber")]
    build_number: u64,
    #[serde(rename = "releaseDate")]
    release_date: String,
}

#[derive(Deserialize)]
struct Name {
    en: String,
}

/// A system's name in each of the client's languages. The SDE has all eight
/// for every system. A missing or a ninth language fails the import: names in
/// it would go unrecognised without anyone noticing.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SystemName {
    en: String,
    de: String,
    fr: String,
    es: String,
    ru: String,
    zh: String,
    ja: String,
    ko: String,
}

impl SystemName {
    /// The fields after the English name's, in the data file's order. A name
    /// that is the same as the English one is left empty.
    fn translations(&self) -> Result<String, Error> {
        let names = [
            &self.de, &self.fr, &self.es, &self.ru, &self.zh, &self.ja, &self.ko,
        ];
        let fields: Vec<&str> = names
            .into_iter()
            .map(|name| {
                let name = clean(name)?;
                Ok(if name == self.en { "" } else { name })
            })
            .collect::<Result<_, Error>>()?;
        Ok(fields.join("\t"))
    }
}

#[derive(Deserialize)]
struct RegionRow {
    #[serde(rename = "_key")]
    id: u32,
    name: Name,
    #[serde(rename = "wormholeClassID")]
    class: Option<i32>,
}

#[derive(Deserialize)]
struct ConstellationRow {
    #[serde(rename = "_key")]
    id: u32,
    #[serde(rename = "wormholeClassID")]
    class: Option<i32>,
}

#[derive(Deserialize)]
struct SystemRow {
    #[serde(rename = "_key")]
    id: u32,
    name: SystemName,
    #[serde(rename = "constellationID")]
    constellation: u32,
    #[serde(rename = "regionID")]
    region: u32,
    #[serde(rename = "securityStatus")]
    security: Option<f64>,
    #[serde(rename = "wormholeClassID")]
    class: Option<i32>,
}

#[derive(Deserialize)]
struct StargateRow {
    #[serde(rename = "solarSystemID")]
    system: u32,
    destination: Destination,
}

#[derive(Deserialize)]
struct Destination {
    #[serde(rename = "solarSystemID")]
    system: u32,
}

#[derive(Deserialize)]
struct SecondarySunRow {
    #[serde(rename = "solarSystemID")]
    system: u32,
    #[serde(rename = "effectBeaconTypeID")]
    beacon: u32,
}

#[derive(Deserialize)]
struct GroupRow {
    #[serde(rename = "_key")]
    id: u32,
    #[serde(rename = "categoryID")]
    category: u32,
}

#[derive(Deserialize)]
struct TypeRow {
    #[serde(rename = "_key")]
    id: u32,
    #[serde(rename = "groupID")]
    group: Option<u32>,
    name: Option<Name>,
}

#[derive(Deserialize)]
struct DogmaRow {
    #[serde(rename = "_key")]
    id: u32,
    #[serde(rename = "dogmaAttributes", default)]
    attributes: Vec<DogmaValue>,
}

#[derive(Deserialize)]
struct DogmaValue {
    #[serde(rename = "attributeID")]
    id: u32,
    value: f64,
}

#[derive(Deserialize)]
struct TriglavianSystem {
    #[serde(rename = "solarSystemID")]
    id: u32,
    #[serde(rename = "solarSystemName")]
    name: String,
    /// Left out for some former invasion systems.
    #[serde(default)]
    statics: Vec<String>,
}

#[derive(Deserialize)]
struct WandererHole {
    name: String,
    src: Vec<String>,
}

#[derive(Deserialize)]
struct WandererSystem {
    #[serde(rename = "solarSystemID")]
    id: u32,
    #[serde(rename = "systemName")]
    name: String,
    statics: Vec<String>,
}
