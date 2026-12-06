# Wormhole statics and effects: SDE coverage, community datasets and licences

Research for #11. Checked on 2026-12-06 against SDE release `20261202T110648Z` (build 3772124) and the repositories at the commits named below. This is not legal advice. Where a licence is missing or unclear, the note says so.

## Question

Which community dataset should supply per-system wormhole statics (and effects, if the SDE lacks them)? Does its licence let us ship the data inside the app, and what attribution does it require? How should the `sde` import tool combine it with CCP's SDE, given CCP's developer licence?

## 1. What the SDE contains today

Source: the SDE API at `https://sde.evetech.net/tranquility/latest/` (documented at <https://developers.eveonline.com/docs/services/static-data/>). It is published as per-table JSONL, single-record JSON or FlatBuffers, with a JSON Schema for each table. "A new release is published whenever the data changes", and "only the current and the previous release are kept". Each table carries a `version` hash, and requests support `ETag`/`If-None-Match`. I downloaded the tables below and queried them directly.

| Need | In the SDE? | Where |
|---|---|---|
| Wormhole class per system | **Yes** | `wormholeClassID` on `mapRegions`, `mapConstellations` and (for a few overrides) `mapSolarSystems`. A system inherits its constellation's class, and a constellation inherits its region's. Resolving that gives all 2,604 J-space systems (31xxxxxx): C1 358, C2 537, C3 506, C4 523, C5 531, C6 118, Thera (12) 1, shattered C13 25, and the Drifter classes 14–18 one each. |
| Hole types | **Yes** | `types` in group 988 "Wormhole" (132 types, including QA and duplicate C729/F216/J244 variants; none is `published`). |
| Hole lifetime | **Yes** | Dogma attribute 1382 `wormholeMaxStableTime`, in **minutes** (e.g. 960 = 16 h, 270 = 4.5 h for A009/C008/…, 720 = 12 h for the newer Pochven holes). |
| Hole mass | **Yes** | 1383 `wormholeMaxStableMass` (total, kg), 1385 `wormholeMaxJumpMass` (kg), 1384 `wormholeMassRegeneration`. |
| Hole target class | **Yes** | 1381 `wormholeTargetSystemClass` (same encoding as `wormholeClassID`; 7/8/9 = high/low/null, 25 = Pochven, −1 on C729). |
| K162 properties | No (by design) | `Wormhole K162` (30831) has none of these attributes, because a K162's properties are those of the hole on the other side. |
| **System effect** per system | **Yes** | `mapSecondarySuns`: 1,038 rows, all in J-space, each with `solarSystemID`, the phenomenon's `typeID` (Pulsar, Magnetar, Black Hole, …) and `effectBeaconTypeID` (e.g. 30866 "Class 3 Pulsar Effects"). The effect strengths are in `systemWideEffects` (beacon `typeID` → `dbuffs[]`). Two rows have a beacon that doesn't match the star type (a Pulsar with "Class 1 Red Giant Effects" and a Red Giant with "Class 1 Wolf Rayet Effects"); the beacon is what applies in game, so key effects on the beacon. |
| **Statics** per system | **No** | No table links a solar system (or a constellation or region) to its static hole types. The attributes 1386–1412 (`wormholeTargetRegion/Constellation/System1..9`) exist in `dogmaAttributes` but aren't set on any wormhole type. |
| Which classes a hole type spawns *in*, and static vs. wandering | **No** | Not encoded. 1457 `wormholeTargetDistribution` is an internal distribution ID, not a list of source classes. |

**Conclusion:** the SDE now covers everything except per-system statics, plus the spawn-source and static/wandering metadata for hole types. The handoff's "statics and effects are not fully in the SDE" is half out of date: **effects are in the SDE** (`mapSecondarySuns` + `systemWideEffects`), so the community dataset only needs to supply **statics**, plus, optionally, the spawn-source classes of each hole type.

One more gap: the five Drifter systems now have SDE names (`Sentinel MZ`, `Liberated Barbican`, `Sanctified Vidette`, `Conflux Eyrie`, `Azdaja Redoubt`), while every community dataset still uses their old J-names. **Join on `solarSystemID`, never on name.**

## 2. CCP's developer licence

Source: Developer License Agreement, <https://developers.eveonline.com/license-agreement> (no "last updated" date; the notice carries © 2014).

- **Grant (§2.1):** "a limited, non-exclusive, worldwide, non-transferrable license and right during the Term to: (a) use, display, and distribute the Game Data within an Application used for the Purpose". So **shipping SDE-derived data inside the app is allowed**, as long as the app meets the "Purpose" below.
- **Game Data (§1.10):** "the data from or related to EVE that CCP, in its sole discretion, makes available for Developer for utilization in an Application". The SDE is Game Data.
- **Purpose:** the Application must be "used solely to enhance Player's enjoyment of EVE and only where the Application is offered for non-commercial and non-profit use". §4.1 says the developer "may not charge any fee in exchange for a Player's access to or use of the Application", and §4.3 says not to "sell, license, or otherwise monetize products of any kind based upon or incorporating parts of EVE", except for the donations and advertising that §4.4 allows. **Polarized must stay free.**
- **Required notice (Proprietary Notices):** Developer shall ensure Licensed Materials retain notices "substantially as follows: "© 2014 CCP hf. All rights reserved. "EVE", "EVE Online", "CCP", and all related logos and images are trademarks or registered trademarks of CCP hf."" Put this in the About screen and the distributed licence/notice file.
- **Third-party data:** "If an Application requires access or use of any third party products or information, Developer shall have and maintain all rights, licenses and consents of such third parties necessary … and upon reasonable request, Developer agrees to produce evidence of such rights". **This is why the community dataset needs a clear licence.**
- **Derivative Works:** defined as "any artistic or literary creation derived from EVE … or any part thereof", which CCP claims to own. But "CCP acknowledges that it does not own any Application". Whether a fact table of observed statics counts as a "Derivative Work" is unclear. In practice it means our app must not claim exclusive rights over the data, and the CCP notice must ship with it.
- **No warranty and revocable:** Licensed Materials are "AS IS"; CCP can terminate "at any time upon written notice", and CCP can remove items from Licensed Materials, after which the licence for that material ends.

## 3. Community candidates

I found the candidates by a GitHub code search for J-space system names across files containing statics, then read each repository directly. "Coverage" means systems with a non-empty statics list out of the 2,604 SDE J-space systems, joined by name; a coverage of 2,599 just means the five renamed Drifter systems under their old names (see §1). "Agreement" compares statics lists system by system across datasets.

### A. Wanderer: `wanderer-industries/wanderer`, `priv/repo/data/wormholeSystems.json` (+ `wormholes.json`)

- **Maintainer:** Wanderer Industries (the open-source mapper behind wanderer.ltd). Data commits by DanSylvest, achichenkov, starkythefox and Dmitry Popov.
- **Upkeep:** the repo is active (last push 2026-11-19). The statics file was fixed in 2024-12, 2025-04 (×2), 2025-09, 2025-10 and 2026-06; the newest commit touching it is `e57b355cf400677bc3da2b1213eebede22fbada6`. The 2024-12 commit message says the fixes are "Based on https://whtype.info/ data". Hole-type metadata (`wormholes.json`) was last changed 2026-04, adding C729 statics to Pochven.
- **Format:** a JSON array of `{solarSystemID, systemName, statics: [code…], wanderers: [code…], effectName}`. `wormholes.json` holds hole types with `src` (spawn classes), `dest`, `static`, `respawn`, mass and lifetime.
- **Coverage:** 2,604 entries; all 2,599 J-name systems have statics, and the five Drifter systems are present under their old names. `effectName` matches the SDE's `mapSecondarySuns` in 100 % of systems.
- **Licence:** **MIT**, in the root `LICENSE` file (<https://github.com/wanderer-industries/wanderer/blob/main/LICENSE>): "MIT License / Copyright (c) 2024 Wanderer Industries / Permission is hereby granted, free of charge, to any person obtaining a copy of this software and associated documentation files (the "Software"), to deal in the Software without restriction, including without limitation the rights to use, copy, modify, merge, publish, distribute, sublicense, and/or sell copies…". The data files have no separate licence, so the repo licence covers them.
- **Redistribution:** allowed. **Attribution:** include the copyright line and the MIT permission notice "in all copies or substantial portions of the Software".
- **Caveat:** the upstream provenance is partly whtype.info, which publishes no licence (see F). MIT from Wanderer is the best grant available; it can't cover rights Wanderer didn't hold, if any exist in plain facts.

### B. Tripwire: `bitbucket.org/daimian/tripwire`, `tools/statics.json`

- **Maintainer:** Josh Glassmaker (Daimian Mercer), with statics curated by Astriania. A GitHub fork, `apettey/tripwire`, imported it on 2026-10-09.
- **Upkeep:** the longest-running curated list. Commits run from 2022 to 2026-05-22 ("May '26 SDE update"), and some commit notes record the evidence (e.g. "3 reports agree it is null"). The newest commit touching it is `c2041043590d31929b2a22ffe57b25d76bc4d1bb`.
- **Format:** a JSON object `{"J000102": ["Q003","Z006"], …}`, keyed by system **name**. `tools/effects.json` and `tools/wormholes.json` sit alongside it.
- **Coverage:** 2,604 of 2,604, including the Drifter systems. It disagrees with Wanderer on **1 system** (J012635: Wanderer adds D382).
- **Licence:** **unclear.** The upstream `README.md` says only "- MIT license", and `package.json` has `"license": "MIT"`. There's **no LICENSE file and no copyright line** in the repository root (checked via the Bitbucket API listing). The `apettey` fork has no root licence either; its README says the upstream is "MIT licensed". A one-line MIT claim without the licence text or a named copyright holder probably still grants MIT terms, but we couldn't reproduce the notice the MIT licence requires us to keep.
- **Verdict:** a good **cross-check** source for the import tool's diff report. Don't bundle it unless the maintainers add a LICENSE file.

### C. WormholeSystems: `wormholesystems/wormholesystems`, `data/static/wormhole_systems.json`

- **Maintainer:** Nicolas Kion (wormhole.systems). The repo has 7 stars.
- **Upkeep:** the data was added on 2026-06-27 ("custom static reference data the legacy WormholeSystems app maintained") and touched once since, on 2026-08-16. It has short public history, and its upstream provenance isn't documented beyond "legacy app".
- **Format:** JSON with an `_encoding` map; the systems carry `id`, `class`, `effect`, `statics` and `shattered`. It is well documented in `docs/database/static.md`.
- **Licence:** **MIT**, root `LICENSE`, "Copyright (c) 2026 WormholeSystems".
- **Agreement:** it disagrees with Wanderer on 3 systems. It is **identical** to eve-nexum's (D) for all 2,599 shared systems, so they're not independent.
- **Verdict:** usable licence, but younger and less maintained than A.

### D. eve-nexum: `GQuantrill/eve-nexum`, `server/data/wormhole_systems.csv`

- **Maintainer:** Graeme Quantrill. The data comes from a single "Initial commit" on 2026-05-11.
- **Format:** CSV `name,id,constellation_id,region_id,class,effect,statics`.
- **Licence:** **AGPL-3.0-or-later** (root `LICENSE`; `web/public/license`). This is copyleft: bundling it could arguably pull AGPL obligations onto the data or the app. **Avoid.**

### E. Older and smaller sources (not recommended)

- **Pathfinder:** `exodus4d/pathfinder`, `export/csv/system_static.csv` (`id;systemId;typeId`). **MIT**, "Copyright (c) 2017 Mark Friedrich". The statics were last updated **2019-09-10** and the repo was last pushed 2024-01; it disagrees with the others on 6–13 systems. **Stale.**
- **Shortcircuit:** `farshield/shortcircuit`, `resources/database/statics.csv`. MIT, but last changed in 2016, and it maps hole types to classes rather than systems.
- **wh-info/map-anoikis:** `data/wh-statics.json`. **No licence file** (GitHub reports none). Updated 2026-04. It disagrees with Wanderer on 8 systems, since it lacks the 2025–26 fixes. **Can't redistribute.**
- **pyhole** (`raylu/pyhole`): no licence and last changed in 2017. **sankage/eve.anoikis**: MIT, but last changed in 2017.
- **zKillboard** `setup/wh_effects.csv`: effects only, which the SDE already covers.

### F. Websites without published data licences

- **anoik.is:** neither the landing page nor `/about` states an operator, licence, terms or data source; it shows only an "EVE Online Partner" badge. There's no download.
- **whtype.info:** run by "Sothis Ast". It says data was "Initially pulled from" Anoik.is, EVE Ref and UniWiki, plus "private research database", and that it is "crosschecked … by constant scanning". It states **no licence or terms** (its `/legal` link returned 404 when fetched).

Both are useful as human references, but **neither licenses redistribution**.

### Agreement summary (systems with differing statics lists)

| | Wanderer | Tripwire | WormholeSystems | wh-info | Pathfinder |
|---|---|---|---|---|---|
| Wanderer | – | 1 | 3 | 8 | 9 |
| Tripwire | | – | 2 | 7 | 13 |

The disputed systems are all known edge cases (J005663, J012635, J000487, J015092, J010366, J011824, plus the Drifter systems' full static lists in Pathfinder). The two most actively curated lists, Wanderer and Tripwire, differ on one system.

## 4. How the `sde` import tool should combine them

1. **From the SDE (authoritative):** systems, regions and constellations; the gate graph; `wormholeClassID` resolved system → constellation → region; hole types from group 988 with attributes 1381/1382/1383/1384/1385 (lifetime minutes → hours); effects from `mapSecondarySuns.effectBeaconTypeID`, with strengths from `systemWideEffects`. Ignore Wanderer's `effectName` and mass/lifetime fields.
2. **From Wanderer `wormholeSystems.json`, pinned to a commit SHA:** take only `statics` and `wanderers`, keyed by `solarSystemID`. Resolve each code (e.g. `"C247"`) to an SDE type by matching `"Wormhole " + code` in group 988, preferring the lowest typeID when there are duplicates. Fail the import if a code doesn't resolve or a `solarSystemID` isn't an SDE J-space system. Optionally take `src`/`static` from `wormholes.json` for hole-type spawn classes.
3. **Diff report:** compare against Tripwire's `statics.json`, read at build time and **not shipped**, and print the systems that disagree, so the pinned SHA gets bumped deliberately.
4. **Ship:** generated static data, `THIRD_PARTY_NOTICES` containing the Wanderer MIT text, and the CCP notice. Record the SDE `buildNumber` and the Wanderer SHA in the generated data's metadata.

## 5. Recommendation

**Use Wanderer's `priv/repo/data/wormholeSystems.json` (MIT, © 2024 Wanderer Industries) for per-system statics only. Take everything else, including system effects, from the SDE.** It is the only candidate that is actively maintained (fixes through 2026), keyed by `solarSystemID`, and backed by a proper LICENSE file that allows redistribution. Its data matches Tripwire, the longest-curated list, on 2,598 of 2,599 shared systems.

**Required attribution in the app (About screen + bundled notices file):**

- "Wormhole statics data from Wanderer (https://github.com/wanderer-industries/wanderer), Copyright (c) 2024 Wanderer Industries, MIT License", followed by the full MIT permission notice.
- "© 2014 CCP hf. All rights reserved. "EVE", "EVE Online", "CCP", and all related logos and images are trademarks or registered trademarks of CCP hf." The app must also stay free (Purpose and §4).

**Licensing risks:**

- (a) Wanderer's own fixes cite whtype.info, which publishes no licence. The MIT grant is clean on its face, but the provenance of the underlying facts isn't fully documented. Lists of in-game facts are probably weakly protected, but database rights (e.g. in the EU) can't be ruled out.
- (b) CCP's licence requires us to hold rights to third-party data and to show proof if asked. Wanderer's LICENSE file is that proof, which is another reason not to bundle Tripwire, wh-info or website-scraped data.
- (c) CCP's licence is revocable and non-commercial.
- (d) If Wanderer ever relicenses, keep the pinned MIT-era commit.
