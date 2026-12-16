# Hole type spawn classes and static/wandering flags

Research for [#249](https://github.com/arrglarks/polarized/issues/249) (map [#248](https://github.com/arrglarks/polarized/issues/248)). It follows the statics research in [#11](https://github.com/arrglarks/polarized/issues/11), which picked Wanderer's `wormholeSystems.json` for per-system statics and flagged the spawn-source class and the static/wandering flag of each hole type as a gap.

**Question:** for each hole type, which classes of system can it spawn in, and is it a static, a wandering hole, or both? Which source says so, and may we bundle it?

## Answer

- **The SDE doesn't encode where a hole type spawns.** It gives only the target class (attr 1381) and an opaque target *distribution* ID (attr 1457).
- **Use Wanderer's `priv/repo/data/wormholes.json`.** It has a `src` list (spawn classes) and a `static` / `respawn` flag for 100 of the SDE's 102 hole codes. It sits in the same MIT repo we already bundle, and the blob at our pinned commit `e57b355` is identical to `main` (blob `4b0f1ae`). It's the only source that's current for Pochven: it has C729 as a Pochven static after patch 2026-03-18.1.
- **Cross-check it at build time** against the per-system statics we already bundle and against Tripwire's `tools/wormholes.json` `from` field (diff report only, not shipped). They agree on 83 of 99 shared types. The 16 that differ are listed under [Disagreements](#disagreements).
- **Gaps:** O753 and R327 (new Pochven-bound types in the SDE) are in neither Wanderer nor upstream Tripwire. K162 has no spawn class by nature. Wanderer's own files contradict each other on the C13 frigate holes and the Drifter holes (details below).
- **Licence:** Wanderer is MIT, and its notice is already in `THIRD_PARTY_NOTICES`. Only the description line needs widening. Tripwire claims MIT only in a README line and has no LICENSE file, so use it as a diff, never as shipped data.

## Sources checked

| Source | What | Version read |
|---|---|---|
| CCP SDE (JSONL) | `types`, `typeDogma`, `dogmaAttributes`, plus a scan of every table for wormhole type IDs | build 3844434, 2026-12-15 (the bundled `static.tsv` is build 3787317; hole rows are unchanged between them) |
| Wanderer, [`priv/repo/data/wormholes.json`](https://github.com/wanderer-industries/wanderer/blob/e57b355cf400677bc3da2b1213eebede22fbada6/priv/repo/data/wormholes.json) | per-type `src`, `dest`, `static`, `respawn` | `e57b355` (same blob as `main` at `9e36a42`, 2026-11-19) |
| Wanderer, `wormholeSystems.json` | per-system `statics` and `wanderers` | `e57b355` |
| Wanderer, `triglavianSystems.json` | per-system `statics` for Pochven (C729) | `e57b355` |
| Wanderer UI, [`SignatureWormholeTypeSelect.tsx`](https://github.com/wanderer-industries/wanderer/blob/main/assets/js/hooks/Mapper/components/mapRootContent/components/SignatureSettings/components/SignatureWormholeTypeSelect/SignatureWormholeTypeSelect.tsx), [`map/constants.ts`](https://github.com/wanderer-industries/wanderer/blob/main/assets/js/hooks/Mapper/components/map/constants.ts) | how `src` tokens are matched | `main` |
| Tripwire, [`tools/wormholes.json`](https://bitbucket.org/daimian/tripwire/src/6142fb6b880afc25464b214ae0aeb8c020f5dd4e/tools/wormholes.json) and `tools/statics.json` | per-type `from`, `leadsTo`; per-system statics | `6142fb6`, 2026-11-19 |
| Tripwire fork [`apettey/tripwire`](https://github.com/apettey/tripwire) | `tools/wormholes.json`, `changes/2026-10-10-game-data/README.md` | `main`, 2026-10-11 |

## What the SDE has

All 132 types in group 988 (`Wormhole`, including 30 `C729` variants, two `F216`, two `J244` and two QA holes) carry six dogma attributes: 1381 `wormholeTargetSystemClass`, 1382 `wormholeMaxStableTime`, 1383 `wormholeMaxStableMass`, 1384 `wormholeMassRegeneration`, 1385 `wormholeMaxJumpMass` and **1457 `wormholeTargetDistribution`** ("the distribution ID of the target wormhole distribution"). Attributes 1386–1412 (`wormholeTargetRegion1..9`, `…Constellation1..9`, `…System1..9`) exist in `dogmaAttributes` but no hole type uses them. Apart from `types` and `typeDogma`, no other SDE table (`typeLists`, `dungeons` and the rest) references a wormhole type ID. So **the SDE has no source class and no static flag.**

Attr 1457 is a reference to a distribution table that the SDE doesn't ship. For ordinary holes its values run 296–304 and track the *target* class (296 = C1 … 302 = HS, 303 = LS, 304 = NS). For four Thera-bound types they instead match the *source* class: F353 (from C1) has 296, T458 (from HS) 302, M164 (from LS) 303, L031 (from NS) 304. Wanderer flags exactly these types, and the other Thera/Pochven/Turnur-bound ones, as `reverse` (see below). My reading is that these holes are generated from the far end, but CCP doesn't document it. Other special values: Drifter-bound holes use 731; Thera's own holes and F135 use 709; each C729 variant has its own value (2925–2990); J377 has 3128, J492 3671, the Pochven types 2949–2953 and 4134–4188. Attr 1457 is no basis for spawn classes.

C729's target class is `-1` in the SDE (one type per variant, 30 variants), so `static.tsv` writes it with an empty target.

## Per-type data

`src` tokens are shown as classes. Counts in "Static in" are the number of systems per class whose Wanderer `statics` list the type. `respawn` values are `static`, `wandering` and `reverse` (Wanderer's [`Respawn` enum](https://github.com/wanderer-industries/wanderer/blob/main/assets/js/hooks/Mapper/types/wormholes.ts), undocumented). `static, wandering` means a static in some systems that can also appear as a wandering hole.

| Type | Leads to (SDE 1381) | Spawns in (Wanderer `src`) | Wanderer `respawn` | Static in (Wanderer per-system) | Tripwire `from` |
|---|---|---|---|---|---|
| A009 | C13 | C1, C2, C3, C4, C5, C6, Thera, C13, NS | wandering | – | C1, C2, C3, C4, C5, C6, Thera, NS |
| A239 | LS | C2 | static | C2 (149) | C2 |
| A641 | HS | HS | wandering | – | HS |
| A982 | C6 | C3, Thera | wandering | – | C3, Thera |
| B041 | C6 | HS | wandering | – | HS |
| B274 | HS | C2 | static | C2 (342) | C2 |
| B449 | HS | LS, NS | wandering | – | LS, NS |
| B520 | HS | C6 | wandering | – | C6 |
| B735 | C15 | HS, LS, NS, `jove` | wandering | – | HS, LS, NS |
| C008 | C5 | C1, C2, C3, C4, C5, C6, Thera, C13 | wandering | C13 (7) | C1, C2, C3, C4, C5, C6, Thera |
| C125 | C2 | C1 | wandering | – | C1 |
| C140 | LS | C5, C6 | wandering | – | C6, C5 |
| C247 | C3 | C4 | static | C4 (260) | C4 |
| C248 | NS | C6 | wandering | – | C6 |
| C391 | LS | C6 | wandering | – | C6 |
| C414 | C17 | HS, LS, NS, `jove` | wandering | – | HS, LS, NS |
| C729 | none (-1) | Pochven | static | Pochven (27, in `triglavianSystems.json`) | HS, LS, NS, Pochven |
| D364 | C2 | C5 | static | C5 (32) | C5 |
| D382 | C2 | C2, C14–C18 | static, wandering | C14 (1), C15 (1), C16 (1), C17 (1), C18 (1), C2 (145) | C2, C14, C15, C16, C17, C18 |
| D792 | HS | C5, C6 | wandering | – | C5 |
| D845 | HS | C3, C4 (shattered) | static | C3 (110), C4 (5) | C3, C4 |
| E004 | C1 | C1, C2, C3, C4, C5, C6, Thera, C13 | wandering | C13 (4) | C1, C2, C3, C4, C5, C6, Thera |
| E175 | C4 | C5 | static, wandering | C5 (93) | C5 |
| E545 | NS | C2 | static | C2 (57) | C2 |
| E587 | NS | Thera | static | Thera (1) | Thera |
| F135 | Thera | C2, C3, C4, C5, C6 | wandering, reverse | – | C2, C3, C4, C5, C6 |
| F216 | Pochven | C2, C3, C4, C5, C6 | wandering, reverse | – | C2, C3, C4, C5, C6 |
| F353 | Thera | C1 | wandering, reverse | – | C1 |
| G008 | C6 | C1, C2, C3, C4, C5, C6, Thera, C13 | wandering | C13 (1) | C1, C2, C3, C4, C5, C6, Thera |
| G024 | C2 | C6 | static | C6 (7) | C6 |
| H121 | C1 | C1 | wandering | – | C1 |
| H296 | C5 | C5 | static, wandering | C5 (241) | C5 |
| H900 | C5 | C4 | static, wandering | C4 (209) | C4 |
| I078 | Pochven | Pochven | wandering | – | Pochven |
| I182 | C2 | C3, Thera | wandering | – | C3, Thera |
| J244 | LS | C1 | static | C1 (111) | C1 |
| J377 | LS | C1, C2, C3, C4, Thera | wandering, reverse | – | C1, C2, C3, C4 |
| J492 | LS | C1, C2, C3, C4, C5, C6 | wandering, reverse | – | C1, C2, C3, C4, C5, C6 |
| K162 | – | – | – | – | **missing** |
| K329 | NS | C4 | wandering | – | C4 |
| K346 | NS | C3, C4 (shattered), C5 (shattered), C6 (shattered) | static | C3 (102), C4 (6), C5 (10), C6 (5) | C3, C4, C5, C6 |
| L005 | C2 | C1, C2, C3, C4, C5, C6, Thera, C13 | wandering | C13 (7) | C1, C2, C3, C4, C5, C6, Thera |
| L031 | Thera | NS | wandering, reverse | – | NS |
| L477 | C3 | C6 | static | C6 (17) | C6 |
| L614 | C5 | C1, NS | wandering | – | C1, NS |
| L687 | Pochven | Pochven | wandering | – | Pochven |
| M001 | C4 | C1, C2, C3, C4, C5, C6, Thera, C13 | wandering | C13 (7) | C1, C2, C3, C4, C5, C6, Thera |
| M164 | Thera | LS | wandering, reverse | – | LS |
| M267 | C3 | C5 | static | C5 (74) | C5 |
| M555 | C5 | HS | wandering | – | HS |
| M609 | C4 | C1 | wandering | – | C1 |
| N062 | C5 | C2, C14–C18 | static, wandering | C2 (41) | C2, C14, C15, C16, C17, C18 |
| N110 | HS | C1 | static | C1 (223) | C1 |
| N290 | LS | C4 | wandering | – | C4 |
| N432 | C5 | LS, NS | wandering | – | LS, NS |
| N766 | C2 | C4 | static | C4 (160) | C4 |
| N770 | C5 | C3, Thera | wandering | – | C3, Thera |
| N944 | LS | LS, NS | wandering | – | LS, NS |
| N968 | C3 | C3, Thera | wandering | – | C3, Thera |
| O128 | C4 | HS, LS, NS | wandering | – | HS, LS, NS |
| O477 | C3 | C2, C14–C18 | static, wandering | C2 (106) | C2, C14, C15, C16, C17, C18 |
| O546 | Pochven | Pochven | wandering | – | Pochven |
| O753 | Pochven | **missing** | **missing** | – | **missing** |
| O883 | C3 | C1, NS | wandering | – | C1, NS |
| P060 | C1 | C4 | static | C4 (92) | C4 |
| Q003 | NS | C1, C2, C3, C4, C5, C6, Thera, C13 | wandering | C13 (25) | C1, C2, C3, C4, C5, C6, Thera |
| Q063 | HS | Thera | static | Thera (1) | Thera |
| Q317 | C1 | C6 | static | C6 (6) | C6 |
| R051 | LS | HS | wandering | – | HS |
| R081 | C4 | Pochven | wandering | – | Pochven |
| R259 | C18 | HS, LS, NS, `jove` | wandering | – | HS, LS, NS |
| R327 | Pochven | **missing** | **missing** | – | **missing** |
| R474 | C6 | C2, C14–C18 | static, wandering | C2 (11) | C2, C14, C15, C16, C17, C18 |
| R943 | C2 | HS, LS, NS | wandering | – | HS, LS, NS |
| S047 | HS | C4 | wandering | – | C4 |
| S199 | NS | LS, NS | wandering | – | LS, NS |
| S804 | C6 | C1, NS | wandering | – | C1, NS |
| S877 | C14 | HS, LS, NS, `jove` | wandering | – | HS, LS, NS |
| T405 | C4 | C3, Thera | wandering | – | C3, Thera |
| T458 | Thera | HS | wandering, reverse | – | HS |
| U210 | LS | C3, C4 (shattered), C5 (shattered) | static | C3 (305), C4 (7), C5 (9) | C3, C4, C5 |
| U319 | C6 | LS, NS | wandering | – | LS, NS |
| U372 | Pochven | NS | wandering, reverse | – | NS |
| U574 | C6 | C4 | static, wandering | C4 (53) | C4 |
| V283 | NS | HS | wandering | – | HS |
| V301 | C1 | C3, Thera | wandering | – | C3, Thera |
| V753 | C6 | C5 | static, wandering | C5 (70) | C5 |
| V898 | LS | Thera | static | Thera (1) | Thera |
| V911 | C5 | C6 | static, wandering | C6 (55) | C6 |
| V928 | C16 | HS, LS, NS, `jove` | wandering | – | HS, LS, NS |
| W237 | C6 | C6 | static, wandering | C6 (16) | C6 |
| X450 | NS | Pochven | wandering | – | Pochven |
| X702 | C3 | HS, LS, NS | wandering | – | HS, LS, NS |
| X877 | C4 | C4 | static, wandering | C4 (272) | C4 |
| Y683 | C4 | C2, C14–C18 | static, wandering | C2 (104) | C2, C14, C15, C16, C17, C18 |
| Y790 | C1 | C5 | static | C5 (21) | C5 |
| Z006 | C3 | C1, C2, C3, C4, C5, C6, Thera, C13 | wandering | C13 (8) | C1, C2, C3, C4, C5, C6, Thera |
| Z060 | NS | C1 | static | C1 (34) | C1 |
| Z142 | NS | C5, C6 | wandering | – | C6, C5 |
| Z457 | C4 | C6 | static, wandering | C6 (17) | C6 |
| Z647 | C1 | C2, C14–C18 | static, wandering | C2 (131) | C2, C14, C15, C16, C17, C18 |
| Z971 | C1 | HS, LS, NS | wandering | – | HS, LS, NS |

### How Wanderer's `src` is meant to be read

Wanderer's own UI ([`SignatureWormholeTypeSelect.tsx`](https://github.com/wanderer-industries/wanderer/blob/main/assets/js/hooks/Mapper/components/mapRootContent/components/SignatureSettings/components/SignatureWormholeTypeSelect/SignatureWormholeTypeSelect.tsx)) offers a type in a system when any `src` token matches the system's class group. `cN-shattered` matches only a shattered system of class N. The class groups come from `SOLAR_SYSTEM_CLASSES_TO_CLASS_GROUPS` in [`map/constants.ts`](https://github.com/wanderer-industries/wanderer/blob/main/assets/js/hooks/Mapper/components/map/constants.ts): `drifter` covers sentinel/barbican/vidette/conflux/redoubt (C14–C18), and `pochven`, `thera` and `c13` are their own groups. **`jove` maps to no system class**, so in Wanderer it never matches anything. An importer should treat it as an error or drop it explicitly.

Wanderer also has a per-system `wanderers` list in `wormholeSystems.json`. Each class gets one uniform list: C1 `C125 F353 H121 L614 M609 O883 S804`; C2 `F135`; C3 `A982 F135 I182 N770 N968 T405 V301`; C4 `K329 N290 S047`; C5 `C140 D792 Z142`; C6 `B520 C140 C248 C391 D792 Z142`; C14–C18 `D382 N062 O477 R474 Y683 Z647`; C13 and Thera empty. It leaves out the frigate holes and the static types that also wander, so it's a subset of `wormholes.json`, not a second opinion. Where it adds information, it's noted below.

## Special cases

- **K162.** It has no source and no target in the SDE (no dogma at all) and is neither static nor wandering. A K162 is the exit of another type. It can sit in any class that some type *leads to*, and its far end is any class that type spawns in. Possible hole types for a K162's far end are derived (every type whose target is this system's class), never bundled.
- **Thera (class 12, system 31000005).** Thera's statics are E587 (→NS), Q063 (→HS) and V898 (→LS) per both Wanderer and Tripwire. Thera is also a spawn source for A982, I182, N770, N968, T405, V301, the seven C13-static frigate types and A009 (Wanderer and Tripwire agree), plus J377 (Wanderer only). The Thera-bound types are F353 (from C1), F135 (C2–C6), T458 (HS), M164 (LS) and L031 (NS), all `wandering, reverse`.
- **Turnur (30002086, low-sec, no special class in the SDE).** The SDE says J377 and J492 lead to LS. Tripwire says J377 leads to "Turnur" and spawns in C1–C4. Wanderer says C1–C4 + Thera, and C1–C6 for J492. Tripwire's `statics.json` gives Turnur the statics B449, N944 and S199. Wanderer has nothing for Turnur, because it only lists J-space and Pochven systems. Since Turnur is an LS system, its holes need no class of their own. Its statics would only come from Tripwire, which we can't ship.
- **Pochven (class 25, 27 systems).** In Wanderer, C729 is a **static in all 27 Pochven systems**, leading to HS, LS, NS or Pochven. Wanderer commit [`6dc0890`](https://github.com/wanderer-industries/wanderer/commit/6dc0890) (2026-04-11) says it "reverses the direction of C729 wormholes due to patch 2026-03-18.1", and [`601bb81`](https://github.com/wanderer-industries/wanderer/commit/601bb81) allowed several destinations. Those statics are in **`triglavianSystems.json`**, which our importer doesn't read yet: `static.tsv` has empty statics for all 27 Pochven systems today. Other Pochven types: F216 (C2–C6 → Pochven) and U372 (NS → Pochven), both `reverse`; R081 (→C4) and X450 (→NS) spawn in Pochven; I078, L687 and O546 run Pochven → Pochven. **O753 and R327** (SDE: → Pochven, 12 h, 1,000,000,000 kg / 375,000,000 kg) are in neither source. The `apettey/tripwire` fork lists them as from LS and NS, but [its notes](https://github.com/apettey/tripwire/blob/main/changes/2026-10-10-game-data/README.md) say this is "inferred, because ESI does not say", from the 2026-10-06.1 patch notes (Delve null-sec and Metropolis low-sec). I didn't verify those patch notes here.
- **Drifter systems C14–C18 (31000001–4, 31000006).** The Drifter-bound types S877 (C14), B735 (C15), V928 (C16), C414 (C17) and R259 (C18) spawn in HS, LS and NS, plus Wanderer's dead `jove` token. Leaving them, Wanderer and Tripwire agree that the C2 set D382, N062, O477, R474, Y683 and Z647 (→C2, C5, C3, C6, C4, C1) spawns in all five. Wanderer's per-system `statics` list only **D382** for each Drifter system, and its `wanderers` list all six. So the defensible reading is: D382 static, the other five wandering. Earlier research (#11) found the same Drifter static lists disputed across mappers.
- **Shattered systems.** The C13s (25 systems, class 13) each list two or three frigate-size types (C008, E004, G008, L005, M001, Q003, Z006) as **statics** in Wanderer's per-system data, and Tripwire's `statics.json` agrees. Yet `wormholes.json` marks all seven `static: false`, and Tripwire's `from` omits C13. A009 (→C13) is wandering only, from C1–C6, Thera and NS (Wanderer also lists C13). Shattered C4/C5/C6 systems (they keep their C4–C6 class in the SDE) carry U210, K346 and D845. Wanderer encodes this as `c4-shattered` and so on. Tripwire lists plain C4/C5/C6, which would wrongly offer these types in every C4–C6. Telling shattered systems apart needs a per-system flag: Wanderer has `shatteredConstellations.json`, or it can be inferred from the per-system statics.
- **Frigate-only holes** (max jump 5,000,000 kg): A009, C008, E004, G008, L005, M001, Q003 and Z006. All wander in C1–C6 and Thera, and A009 also comes from NS. The seven besides A009 are statics in C13s (see above). The 62,000,000 kg types (H121, Z971, the C1 statics and others) aren't frigate-only. The SDE's jump mass already tells the two groups apart, so no extra data is needed.

## Disagreements

Wanderer `src` against Tripwire `from` (99 shared types, 16 differ, with `drifter` expanded and `-shattered` folded):

| Type(s) | Wanderer | Tripwire | Likely right |
|---|---|---|---|
| C008, E004, G008, L005, M001, Q003, Z006, A009 | include C13 | omit C13 | Wanderer, for the seven: both sources' per-system statics list them in C13s. A009 is unconfirmed |
| S877, B735, V928, C414, R259 | + `jove` | HS, LS, NS | same in effect: `jove` matches nothing |
| C729 | Pochven only, static | from HS/LS/NS/Pochven *to* Pochven | Wanderer: Tripwire predates patch 2026-03-18.1, and so does the apettey fork |
| D792 | C5, C6 | C5 | Wanderer: also in every C6's `wanderers` list |
| J377 | C1–C4, Thera | C1–C4 | unresolved |

Not visible in that diff:

- **Static flag vs per-system statics (inside Wanderer):** the seven C13 frigate types are static in C13 systems but flagged `static: false`. N062, O477, R474, Y683 and Z647 are flagged `static` but are statics only in C2s, not in Drifter systems. C729 is flagged `static`, but its systems are in `triglavianSystems.json`, not `wormholeSystems.json`.
- **F135:** `src` says C2–C6, but `wanderers` lists it only in C2 and C3.
- **Thera:** `src` lists Thera for 15 types, but Thera's `wanderers` list is empty.
- **Shattered qualifiers:** Tripwire has none (see above).
- **Missing types:** O753 and R327 are missing from both mappers, and K162 is absent from Tripwire by design.
- **Tripwire has no static/wandering flag at all.** A type's static status can only be inferred there from `statics.json`.

Masses and lifetimes also differ between the mappers and the SDE (for example C140's jump mass is 1,350,000,000 kg in Wanderer and 2,000,000,000 kg in Tripwire and the SDE). That doesn't matter here, because `static.tsv` takes them from the SDE.

## Licence and attribution

- **Wanderer:** MIT (`LICENSE` at the repo root, "Copyright (c) 2024 Wanderer Industries", and the GitHub licence API reports `MIT`). `wormholes.json`, `triglavianSystems.json` and `wormholeSystems.json` sit in the same repo under the same licence. `THIRD_PARTY_NOTICES` already carries the copyright line and permission notice. Its description ("Per-system wormhole statics come from Wanderer's `priv/repo/data/wormholeSystems.json`…") must widen to name `wormholes.json` (hole type spawn classes) and `triglavianSystems.json` (Pochven statics) at the pinned commit. The About screen credit stays as it is. The provenance caveat from #11 still applies: Wanderer's 2024-12 fix commit cites whtype.info, which publishes no licence.
- **Tripwire (`daimian/tripwire`):** the README says "MIT license", but there's no LICENSE file and no named copyright holder, and the `apettey/tripwire` fork has no licence either (GitHub API: `null`). Use it at build time as a diff only, and don't ship its data. That rules out Turnur's statics, which only Tripwire has.
- **CCP:** unchanged. The SDE notice is already in `THIRD_PARTY_NOTICES`.

## How `sde-import` would add it (sketch)

1. **Inputs:** fetch `wormholes.json` and `triglavianSystems.json` from Wanderer at `WANDERER_COMMIT`, next to `wormholeSystems.json`. Bump the commit only deliberately.
2. **Parse** each `wormholes.json` entry into `{name, src: [token], static: bool, respawn: [static|wandering|reverse]}`. Map tokens to SDE class IDs: `c1`…`c6` → 1–6, `hs`/`ls`/`ns` → 7/8/9, `thera` → 12, `c13` → 13, `drifter` → 14–18, `pochven` → 25, and `cN-shattered` → class N with a shattered-only marker. Fail on any unknown token, but allow-list `jove` as dropped, with a warning. Fail on any code that isn't an SDE group-988 type, as the statics join does.
3. **Static set:** derive "static in class X" from the per-system statics (`wormholeSystems.json` + `triglavianSystems.json`), joined on `solarSystemID`, rather than trusting the type-level `static` flag. Derive "wandering in class X" from `src` where `respawn` contains `wandering`. Warn when the two disagree (the C13 and Drifter cases above), so the pinned data is reviewed.
4. **Output:** add `src` (space-separated class IDs, shattered ones suffixed, for example `4s`) and a `spawn` field (`static`, `wandering`, `both`, or empty for K162) as two trailing columns on each `h` row. Bump the format header to `polarized-sde 2`, since the `h` arm in `Sde::parse` matches an exact arity. Pochven statics fill the existing `s` row `statics` column.
5. **Gaps:** SDE codes missing from Wanderer (O753, R327) get empty `src` and a warning, never a guess. Inference then treats them as "could spawn anywhere". K162 stays empty.
6. **Diff report:** extend the existing Tripwire statics diff to compare `from` with `src` and print the differences, without shipping Tripwire data.
