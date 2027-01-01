# How other mappers count mass

Research for [#779](https://github.com/arrglarks/polarized/issues/779), on the map [#777](https://github.com/arrglarks/polarized/issues/777). Read on 1 January 2027. It reports what the tools do and what that teaches us; it decides nothing.

**How each claim is known.** From reading the source at the commits below, or from the tool's own issues, release notes and docs, linked where used. Nothing was built or run, so claims about behaviour are what the code says. **Inferred** marks my own conclusions. What a tool assumes about the game (±10%, 50 kt for a propulsion module) is only its assumption; [#778](https://github.com/arrglarks/polarized/issues/778) covers the game itself.

"Pass" is #777's working name for one ship going through once. 1 kt is 1,000,000 kg.

## Summary

1. **Everyone starts from the bare hull.** All the mappers that count take the ship type from ESI and its mass from static data (Daytripper uses a round figure per hull class). None sees a propulsion module, and only HOLR can read a fit from EVE, with extra permissions.
2. **Most show one number, not a range.** Wanderer and Tripwire only add up what passed. Pathfinder, WormholeSystems and Daytripper subtract that from the nominal total. Nexum and LGI.tools show a range from ±10%.
3. **Where a report changes the count, it is mostly a floor at the nominal 50% or 90% gone.** That loses information: in Pathfinder, passes made after a report can change nothing. LGI.tools ties each report to the mass counted when it was made, and is the closest to what #777 asks for.
4. **With two connections between the same systems, most take the first one they find**, or can't have two. HOLR counts nothing when it can't tell.
5. **What users ask for most is to say "hot" or "Higgs", or an exact mass, on each pass, and afterwards.** Tripwire's switches have to be set before the jump, and a user reports that this goes wrong. Wanderer, Pathfinder, WormholeSystems, Nexum, HOLR and Daytripper let a pass be corrected later.
6. **No mapper has settled unseen passes.** Most only warn about them. LGI.tools lets its lower end drop to zero until somebody reports a state.

## What was read

| Tool | Commit | Kind |
| --- | --- | --- |
| [Wanderer](https://github.com/wanderer-industries/wanderer) | `6546bf27`, 2026-12-29 | Mapper |
| [Pathfinder](https://github.com/goryn-clade/pathfinder), the maintained fork | `e892ac9b`, 2026-12-26 | Mapper. The [original](https://github.com/exodus4d/pathfinder) last changed in 2020; its issues are used below |
| [Tripwire](https://bitbucket.org/daimian/tripwire) | `a9c49177`, 2026-11-08 | Mapper |
| [WormholeSystems](https://github.com/wormholesystems/wormholesystems) | `bb40d50b`, 2026-12-31 | Mapper with a rolling sheet |
| [Nexum](https://github.com/GQuantrill/eve-nexum) | `3266d1a7`, 2026-12-31 | Mapper with a rolling calculator and planner |
| [LGI.tools](https://github.com/StorminRH/lgi-tools) ("Atlas") | `b0bfeff3`, 2026-12-29 | Mapper |
| [HOLR](https://github.com/eve-forge/holr) | `53f724ed`, 2026-12-30 | Mapper |
| [WHMapper](https://github.com/pfh59/eve-whmapper) | `99ba61ac`, 2026-12-22 | Mapper |
| [Daytripper](https://github.com/KingVoodoo/Daytripper) | `6ded7dab`, 2026-10-03 | Desktop mapper for one user |
| [eve-wormhole-roller](https://github.com/ikogan/eve-wormhole-roller) | `77a43f61`, 2026-03-24 | Rolling calculator |
| [WH-roller-beta](https://github.com/BIGMOS/WH-roller-beta) | `b4686b38`, 2026-09-11 | Rolling calculator |

Wanderer, Pathfinder and Tripwire are long established. WormholeSystems has 8 stars on GitHub, and LGI.tools, HOLR, Daytripper and the two calculators have two or fewer, so they are sources of ideas, not evidence of what players use.

**Not covered:** Tripwire's issue tracker can't be read any more (Bitbucket has retired its issues API and the page answers 404), so its users' wishes come from its [forum thread](https://forums.eveonline.com/t/tripwire-signature-mapping-tool/6024). Discord servers weren't read, and much of the talk about these tools is there. I found no closed-source rolling calculator whose docs say how it counts.

## Side by side

| | A pass records | Mass comes from | Prop module, fit | Shows | Report changes the count? | Members can |
| --- | --- | --- | --- | --- | --- | --- |
| **Wanderer** | character, ship type and name, mass if edited, time, direction | hull | exact mass typed on the pass | sum of passes only | no | change a pass's mass |
| **Pathfinder** | character, ship type, mass, time; **no direction** | hull | exact mass typed on the pass | one number left, and a percentage | yes, floor at 50% or 90% of nominal | add, edit, remove, restore |
| **Tripwire** | character, ship type, flags for prop and Higgs, time, direction | hull, looked up when shown | two switches set before the jump | sum "of ~" the nominal total | no | nothing |
| **WormholeSystems** | character, ship type and name, mass, time, direction, whether by hand | hull | exact mass typed on the pass | one number left, and a percentage | no | add, edit, remove, undo |
| **Nexum, jump log** | character, ship type, mass, hot or cold, time, direction | hull | hot/cold switch on the pass | sum of passes | no | switch hot/cold, clear all |
| **Nexum, calculator** | ship, mass, hot or cold, time, direction | typed, a pasted fit, or the current hull | cold and hot mass per ship | range of ±10% | yes | fly a pass, undo, type the mass gone |
| **LGI.tools** | **no list**: a running total, with readings over time | hull | none found | range, or nothing for a hole that regains mass | yes, tied to the count at that time | nothing found for a pass |
| **HOLR** | character, ship, mass, time, direction, seen or by hand | hull, or the pilot's setting for that ship | always hot, always cold, or ask after each jump | sum and nominal total; a range only when the type is unknown | no; the count raises the state | add, change the mass |
| **WHMapper** | character, ship type and item, mass, time | hull | none | the list, **without mass** | no | nothing |
| **Daytripper** | character, ship type and name, mass, time, direction | a round figure per hull class | words in the ship's name, or four buttons on the pass | one number left, and a percentage | no; the count overwrites the state | add, set hot or Higgs, remove (one user only) |

## What a pass records, and where mass comes from

- **Wanderer** stores a pass with no mass ([map_server_connections_impl.ex:644-655](https://github.com/wanderer-industries/wanderer/blob/6546bf270f4825aeae8777609c2ec3ceafe61efb/lib/wanderer_app/map/server/map_server_connections_impl.ex#L644-L655)). The panel uses the mass somebody typed, or else the hull's ([Connections.tsx:23](https://github.com/wanderer-industries/wanderer/blob/6546bf270f4825aeae8777609c2ec3ceafe61efb/assets/js/hooks/Mapper/components/mapRootContent/components/Connections/Connections.tsx#L23)). So an assumed mass and a stated one stay apart. Its [guide](https://github.com/wanderer-industries/wanderer/blob/6546bf270f4825aeae8777609c2ec3ceafe61efb/priv/posts/2024/09-19-connection-info.md) says the mass is "estimated based on the ship type only" and covers tracked characters only.
- **Pathfinder** copies the hull's mass into the pass ([ConnectionModel.php:619-633](https://github.com/goryn-clade/pathfinder/blob/e892ac9b129220eaeda22d57137f5c819b2355a4/app/Model/Pathfinder/ConnectionModel.php#L619-L633)) and marks passes entered by hand ([Log.php:21-45](https://github.com/goryn-clade/pathfinder/blob/e892ac9b129220eaeda22d57137f5c819b2355a4/app/Controller/Api/Rest/Log.php#L21-L45)). Its author calls the count "a **rough estimation**" that gives "the **minimum** mass reduction of a hole" ([#676](https://github.com/exodus4d/pathfinder/issues/676)).
- **Tripwire** stores the ship type and looks its mass up when the panel opens. A ship it has no mass for is left out of the list and the sum without a word ([mass-dialog.js:72-98](https://bitbucket.org/daimian/tripwire/src/a9c49177eb4f695497d26103bc632a496ee08b2d/app/js/dialogs/mass-dialog.js#lines-72:98)).
- **WormholeSystems** stores the hull's mass, or 0 when it isn't known: "Losing the mass understates the hole's, but losing the jump is worse" ([jumps.rs:588-596](https://github.com/wormholesystems/wormholesystems/blob/bb40d50b039f714785e7e05cc5e3e30cdc5ec64a/src/maps/jumps.rs#L588-L596)).
- **HOLR** takes a mass only from a ship seen on both sides of the jump ([tracking.rs:565-576](https://github.com/eve-forge/holr/blob/53f724ed64024e918be885d51d4bbfa6153ad515/src/tracking.rs#L565-L576)), which guards against a ship changed around the time of the jump. It marks masses that are only the bare hull as estimated ([maps.rs:2690-2704](https://github.com/eve-forge/holr/blob/53f724ed64024e918be885d51d4bbfa6153ad515/src/maps.rs#L2690-L2704)).
- **Daytripper** sorts hulls into classes with one round mass each, such as 100 kt for a battleship ([wormhole-chain-ui.ts:123-234](https://github.com/KingVoodoo/Daytripper/blob/6ded7dab15a0ed611c13f247755f5aa5ae7b7604/src/wormhole-chain-ui.ts#L123-L234)).

## Propulsion modules and fits

- **A switch before the jump (Tripwire).** Two icons, "Jumping hot" and "Higgs Anchor fitted", apply to the next jumps and go off when the ship changes ([toggles](https://bitbucket.org/daimian/tripwire/src/a9c49177eb4f695497d26103bc632a496ee08b2d/app/js/mass.js), [reset](https://bitbucket.org/daimian/tripwire/src/a9c49177eb4f695497d26103bc632a496ee08b2d/app/js/tripwire/esi.js#lines-148:152)). Hot adds 50 kt, or 500 kt for hulls over 500 kt, and Higgs then doubles the whole ([mass-dialog.js:81](https://bitbucket.org/daimian/tripwire/src/a9c49177eb4f695497d26103bc632a496ee08b2d/app/js/dialogs/mass-dialog.js#lines-81)). There is one pair of switches for all characters tracked in that browser. Nothing in the panel changes them afterwards. A user wrote that toggles set before the jump "never go correctly enough", and asked to set them in the mass window at any time and to add a line of their own ([post 208](https://forums.eveonline.com/t/tripwire-signature-mapping-tool/6024/208), October 2024). The code read still has neither.
- **A switch on the pass (Nexum's jump log).** Each pass is cold until somebody marks it hot, which adds 50 kt for every hull, capitals too ([ConnectionPanel.tsx:1077-1090](https://github.com/GQuantrill/eve-nexum/blob/3266d1a79b30ca98a7857be8f4ca806a7eb9ac7c/web/src/components/ui/ConnectionPanel.tsx#L1077-L1090), [constant](https://github.com/GQuantrill/eve-nexum/blob/3266d1a79b30ca98a7857be8f4ca806a7eb9ac7c/web/src/utils/rolling.ts#L71-L73)).
- **Ask after the jump (HOLR).** For each ship, a pilot picks always hot, always cold or ask. "Ask records cold mass immediately. Confirm each detected jump or the displayed group later" ([guide](https://github.com/eve-forge/holr/blob/53f724ed64024e918be885d51d4bbfa6153ad515/docs/guide.md)).
- **Four buttons on the pass (Daytripper).** A battleship's pass has "Cold 100M", "Hot 148M", "Higgs Cold 200M" and "Higgs Hot 300M" ([wormhole-chain-ui.ts:5858-5905](https://github.com/KingVoodoo/Daytripper/blob/6ded7dab15a0ed611c13f247755f5aa5ae7b7604/src/wormhole-chain-ui.ts#L5858-L5905)).
- **An exact mass on the pass** (Wanderer, Pathfinder, WormholeSystems, HOLR). In the two with a ship picker, Pathfinder and WormholeSystems, picking a ship fills in its hull mass, which can then be changed.
- **Cold and hot mass of a ship, remembered** (Nexum, WormholeSystems' rolling sheet, both calculators). WormholeSystems starts with 200 and 300 kt and remembers what is typed in that browser ([RollingDialog.svelte:36-52](https://github.com/wormholesystems/wormholesystems/blob/bb40d50b039f714785e7e05cc5e3e30cdc5ec64a/frontend/src/routes/maps/%5Bid%5D/components/overlays/RollingDialog.svelte#L36-L52)).
- **A pasted fit (Nexum's planner).** It reads the text EVE and pyfa copy: plates always count, the heaviest propulsion module only when hot, and a Higgs Anchor then raises the whole by its percentage ([fitMass.ts](https://github.com/GQuantrill/eve-nexum/blob/3266d1a79b30ca98a7857be8f4ca806a7eb9ac7c/web/src/utils/fitMass.ts)). The numbers come from two SDE attributes, `massAddition` (796) and `massBonusPercentage` (1131) ([shipMass.ts:3-17](https://github.com/GQuantrill/eve-nexum/blob/3266d1a79b30ca98a7857be8f4ca806a7eb9ac7c/server/src/services/shipMass.ts#L3-L17)). WH-roller-beta uses the same two and the same order ([README](https://github.com/BIGMOS/WH-roller-beta/blob/b4686b3896d034f4fc55a14fdd9eb2ab976de261/README.md)). This needs no ESI permission.
- **The fit read from ESI (HOLR).** Optional, with three more permissions (assets, skills, implants). Its docs warn that assets "can lag by an hour" ([docs](https://github.com/eve-forge/holr/blob/53f724ed64024e918be885d51d4bbfa6153ad515/docs/self-hosting.md)). #777 has ruled this way out for us.
- **The ship's name (Daytripper).** Words such as "higgs", "hot" or "mwd" in it change the mass ([wormhole-chain-ui.ts:127-129](https://github.com/KingVoodoo/Daytripper/blob/6ded7dab15a0ed611c13f247755f5aa5ae7b7604/src/wormhole-chain-ui.ts#L127-L129)).

## Which connection a jump counts for

| Tool | With two connections between the same systems |
| --- | --- |
| Wanderer | Can't happen: connections are keyed by the pair ([map.ex:583-600](https://github.com/wanderer-industries/wanderer/blob/6546bf270f4825aeae8777609c2ec3ceafe61efb/lib/wanderer_app/map.ex#L583-L600)) |
| Pathfinder | The first one the database returns ([MapModel.php:1454-1471](https://github.com/goryn-clade/pathfinder/blob/e892ac9b129220eaeda22d57137f5c819b2355a4/app/Model/Pathfinder/MapModel.php#L1454-L1471)) |
| Tripwire | The first one the database returns ([tripwire.sql:484-512](https://bitbucket.org/daimian/tripwire/src/a9c49177eb4f695497d26103bc632a496ee08b2d/.docker/mysql/tripwire.sql#lines-484:512)) |
| WormholeSystems | The first one returned, though its docs say each of two such holes has its own mass ([jumps.rs:619-632](https://github.com/wormholesystems/wormholesystems/blob/bb40d50b039f714785e7e05cc5e3e30cdc5ec64a/src/maps/jumps.rs#L619-L632), [docs](https://github.com/wormholesystems/wormholesystems/blob/bb40d50b039f714785e7e05cc5e3e30cdc5ec64a/frontend/src/docs/02-signatures/03-linking-wormholes.md#L15)) |
| Nexum | The first one in the map's list ([useLocationTracking.ts:393-402](https://github.com/GQuantrill/eve-nexum/blob/3266d1a79b30ca98a7857be8f4ca806a7eb9ac7c/web/src/hooks/useLocationTracking.ts#L393-L402)) |
| LGI.tools | Refuses: a second live connection between a pair is an error ([mapJumpAuthoring.ts:179-187](https://github.com/StorminRH/lgi-tools/blob/b0bfeff3a86f1eb72c04e0bee06e9c834ee3093b/convex/mapJumpAuthoring.ts#L179-L187)) |
| HOLR | None: it counts a pass only if exactly one connection fits ([tracking.rs:987-1007](https://github.com/eve-forge/holr/blob/53f724ed64024e918be885d51d4bbfa6153ad515/src/tracking.rs#L987-L1007)) |

None of them asks which of two mapped connections a jump went through. Several do ask which *signature* was jumped, when a jump could map more than one.

**LGI.tools uses the ship's mass as evidence.** When it looks for the signature a jump went through, it drops holes whose max jump mass is under the hull's ([hole-matching.ts:72-90](https://github.com/StorminRH/lgi-tools/blob/b0bfeff3a86f1eb72c04e0bee06e9c834ee3093b/src/data/maps/hole-matching.ts#L72-L90)). The same would work for two connections of different sizes (inferred).

**In Tripwire, a pass can be lost to another group's map.** The trigger looks for the connection among all groups on the server, but files the pass under the character's own group, and the panel asks for both to match ([trigger](https://bitbucket.org/daimian/tripwire/src/a9c49177eb4f695497d26103bc632a496ee08b2d/.docker/mysql/tripwire.sql#lines-490:508), [panel](https://bitbucket.org/daimian/tripwire/src/a9c49177eb4f695497d26103bc632a496ee08b2d/public/mass.php#lines-20)). That may be part of the "issues with mass tracking accuracy" its [1.21 notes](https://forums.eveonline.com/t/tripwire-signature-mapping-tool/6024/184) admit (inferred).

### The jump that maps the hole

- **Tripwire** once missed it. Since 1.27 mass is "correctly tracked when first jumping into an unmapped hole" ([post 201](https://forums.eveonline.com/t/tripwire-signature-mapping-tool/6024/201)), through a separate path ([signatures.php:432-459](https://bitbucket.org/daimian/tripwire/src/a9c49177eb4f695497d26103bc632a496ee08b2d/signatures.php#lines-432:459)).
- **WormholeSystems** keeps a jump with no connection for a while. A connection made within 120 seconds takes it over; otherwise it is deleted after 10 minutes ([jumps.rs:528-531](https://github.com/wormholesystems/wormholesystems/blob/bb40d50b039f714785e7e05cc5e3e30cdc5ec64a/src/maps/jumps.rs#L528-L531)).
- **Wanderer** stores passes by pair of systems and shows those since the connection was added ([map_chain_passages_repo.ex:4-30](https://github.com/wanderer-industries/wanderer/blob/6546bf270f4825aeae8777609c2ec3ceafe61efb/lib/wanderer_app/repositories/map_chain_passages_repo.ex#L4-L30)). The jump that adds the connection is stored just before the connection is ([map_server_connections_impl.ex:644-710](https://github.com/wanderer-industries/wanderer/blob/6546bf270f4825aeae8777609c2ec3ceafe61efb/lib/wanderer_app/map/server/map_server_connections_impl.ex#L644-L710)), so it is on the edge of being left out. I didn't check how the times are rounded, so I can't say how often that happens.

### Doubles

- **Two sources for one pass (HOLR).** A pass entered by hand replaces the seen one for the same character, ship and direction within 45 seconds, and a seen one isn't added when the one by hand is already there ([by hand](https://github.com/eve-forge/holr/blob/53f724ed64024e918be885d51d4bbfa6153ad515/src/maps.rs#L2719-L2727), [seen](https://github.com/eve-forge/holr/blob/53f724ed64024e918be885d51d4bbfa6153ad515/src/tracking.rs#L1005-L1007)).
- **Two windows with one character (Nexum)** can log a jump twice, by its own account ([PR 587](https://github.com/GQuantrill/eve-nexum/pull/587)).
- **Repeats (Pathfinder).** In 2019 each jump was logged again every few seconds, and all recorded mass had to be deleted ([#822](https://github.com/exodus4d/pathfinder/issues/822)).

## One number or a range, and what a report does

### Each tool's rule

- **Tripwire:** "Total recorded: 600kt of ~2000kt". A tooltip says "Wormhole mass can be ±10%, and there might be unrecorded jumps" ([tripwire.php:1076](https://bitbucket.org/daimian/tripwire/src/a9c49177eb4f695497d26103bc632a496ee08b2d/tripwire.php#lines-1076)).
- **WormholeSystems:** the nominal total minus the sum ([mass.ts:19-28](https://github.com/wormholesystems/wormholesystems/blob/bb40d50b039f714785e7e05cc5e3e30cdc5ec64a/frontend/src/lib/map/mass.ts#L19-L28)). The reported state stands next to it and isn't compared.
- **Pathfinder:** the same, but reduced makes the mass gone at least 50% of the nominal total, and critical at least 90% ([connection_info.js:605-630](https://github.com/goryn-clade/pathfinder/blob/e892ac9b129220eaeda22d57137f5c819b2355a4/js/app/ui/module/connection_info.js#L605-L630)). It takes the larger of that and the sum, so passes after the report change nothing until the sum overtakes it. By default it also subtracts the ship you are in (an icon turns that off), and says "will collapse" when nothing is left ([connection_info.js:690-710](https://github.com/goryn-clade/pathfinder/blob/e892ac9b129220eaeda22d57137f5c819b2355a4/js/app/ui/module/connection_info.js#L690-L710)).
- **eve-wormhole-roller:** the same floor, plus the passes made after the report, which fixes that flaw ([app.js:630-657](https://github.com/ikogan/eve-wormhole-roller/blob/77a43f61231f6ed47dd9fb36df47f76916684a8e/js/app.js#L630-L657)). It allows for a total up to 10% over the nominal one, but not under it.
- **Nexum's calculator:** ±10% minus what went through. Setting a state by hand overwrites the mass gone with 50% or 90% of the nominal total ([ConnectionPanel.tsx:68-81](https://github.com/GQuantrill/eve-nexum/blob/3266d1a79b30ca98a7857be8f4ca806a7eb9ac7c/web/src/components/ui/ConnectionPanel.tsx#L68-L81)), and each pass sets the state from the worst case. It treats a pass as "safe", "risky" or "collapse" by where it lands in the ±10% ([rolling.ts:41-48](https://github.com/GQuantrill/eve-nexum/blob/3266d1a79b30ca98a7857be8f4ca806a7eb9ac7c/web/src/utils/rolling.ts#L41-L48)).
- **Nexum's roll plan:** each state seen narrows the hole's *real total*. With `u` gone, reduced means the total is between `u/0.9` and `2u`. If the states can't all be true, it drops them and goes back to ±10% ([rollPlanner.ts:103-143](https://github.com/GQuantrill/eve-nexum/blob/3266d1a79b30ca98a7857be8f4ca806a7eb9ac7c/web/src/utils/rollPlanner.ts#L103-L143)). This is right only if every pass was counted.
- **LGI.tools:** each report is kept with the mass counted when it was made. It gives a band of what was left then (reduced: 10% of the smallest total to 50% of the largest), and later passes come off both ends. An earlier report's upper end still counts, its lower end doesn't, as unseen passes may have used it. A report that contradicts the count sets it anew, and a healthier state starts over ([bands](https://github.com/StorminRH/lgi-tools/blob/b0bfeff3a86f1eb72c04e0bee06e9c834ee3093b/src/data/eve-data/wormhole-contract.ts#L192-L254), [passes](https://github.com/StorminRH/lgi-tools/blob/b0bfeff3a86f1eb72c04e0bee06e9c834ee3093b/src/data/eve-data/wormhole-contract.ts#L294-L320)). With no report, the lower end is zero.
- **HOLR:** the count raises the state to reduced over 50% and critical over 90% of the nominal total ([maps.rs:651-666](https://github.com/eve-forge/holr/blob/53f724ed64024e918be885d51d4bbfa6153ad515/src/maps.rs#L651-L666)). It closes the connection by itself at 110%, and opens it again when a pass is corrected ([lifecycle.rs:629-635](https://github.com/eve-forge/holr/blob/53f724ed64024e918be885d51d4bbfa6153ad515/src/maps/lifecycle.rs#L629-L635)).
- **Daytripper:** the count sets the state after every jump, also back to stable when a member had set critical ([wormhole-chain-ui.ts:1676-1696](https://github.com/KingVoodoo/Daytripper/blob/6ded7dab15a0ed611c13f247755f5aa5ae7b7604/src/wormhole-chain-ui.ts#L1676-L1696)).

### The same hole in each

A hole type of 2,000 kt, so really 1,800 to 2,200. First 600 kt is counted, then a member reports reduced, then 300 kt more passes. Mass left in kt, **worked out by hand from the code**:

| | 600 counted | Reduced is reported | 300 more passes |
| --- | --- | --- | --- |
| Tripwire | "600 of ~2000" | no change | "900 of ~2000" |
| WormholeSystems | 1,400 | 1,400 | 1,100 |
| Pathfinder, without your own ship | 1,400 | 1,000 | 1,000 |
| eve-wormhole-roller, to collapse it | 1,400–1,600 | 1,000–1,200 | 700–900 |
| Nexum's calculator | 1,200–1,600 | 800–1,200 | 500–900 |
| Nexum's roll plan | 1,200–1,600 | 1,200–1,600, report dropped | 900–1,300 |
| LGI.tools | 0–1,600 | 180–1,100 | 0–800 |

600 kt alone can't make a hole of 1,800 kt or more reduced, so here passes went unseen. Going by the tools' own ±10%, 50% and 10%, what is really left after the report is between 180 and 1,100 (inferred). Only LGI.tools gives that. WormholeSystems and Nexum's roll plan show more left than there can be, and the rest that give a number are surer of it than they can be.

The price shows when nothing was missed. With all 1,000 kt counted and reduced reported, LGI.tools still says 180–1,100, while Nexum's roll plan gets to 800–1,000. The difference is whether the count is known to be complete (inferred).

**An order problem LGI.tools handles:** a jump can reach the app after a report that was really made later than it. Such a jump counts as made before the report ([mapJumpAuthoring.ts:189-211](https://github.com/StorminRH/lgi-tools/blob/b0bfeff3a86f1eb72c04e0bee06e9c834ee3093b/convex/mapJumpAuthoring.ts#L189-L211)).

### Unknown types and holes that regain mass

- **Unknown type.** Tripwire guesses a size from the systems at both ends and labels it "(Inferred hole type)" ([wormholeAnalysis.js:58-92](https://bitbucket.org/daimian/tripwire/src/a9c49177eb4f695497d26103bc632a496ee08b2d/app/js/wormholeAnalysis.js#lines-58:92)). HOLR shows a range over every type that could fit ([maps.rs:669-676](https://github.com/eve-forge/holr/blob/53f724ed64024e918be885d51d4bbfa6153ad515/src/maps.rs#L669-L676)). Nexum's fleet check says "unknown", and still checks the ship's size against the hole's ([fleetTransit.ts:40-45](https://github.com/GQuantrill/eve-nexum/blob/3266d1a79b30ca98a7857be8f4ca806a7eb9ac7c/web/src/utils/fleetTransit.ts#L40-L45)).
- **Holes that regain mass.** LGI.tools gives no estimate ([wormhole-contract.ts:214-227](https://github.com/StorminRH/lgi-tools/blob/b0bfeff3a86f1eb72c04e0bee06e9c834ee3093b/src/data/eve-data/wormhole-contract.ts#L214-L227)), WH-roller-beta warns that its counts are too optimistic ([README](https://github.com/BIGMOS/WH-roller-beta/blob/b4686b3896d034f4fc55a14fdd9eb2ab976de261/README.md)), and HOLR works the regained mass in when it decides whether a hole is gone ([lifecycle.rs:636-654](https://github.com/eve-forge/holr/blob/53f724ed64024e918be885d51d4bbfa6153ad515/src/maps/lifecycle.rs#L636-L654)).

## Whether a ship can go through

- **Pathfinder** warns when the ship you are in is over the max jump mass, or would use up what is left. Having your own ship in "Mass left" confuses people: one reported it as a wrong calculation ([#789](https://github.com/exodus4d/pathfinder/issues/789)). The author answered that it is what would be left after that user's next jump.
- **Nexum's fleet check** tells these apart: too big, won't all get through, may not hold, gets through but leaves it critical, fine, and unknown. A round trip counts twice ([fleetTransit.ts:83-96](https://github.com/GQuantrill/eve-nexum/blob/3266d1a79b30ca98a7857be8f4ca806a7eb9ac7c/web/src/utils/fleetTransit.ts#L83-L96)).
- **Nexum's calculator** asks first when a pass will collapse the hole, and says if that strands the ship.
- **All the planners keep one rule:** a hole may only collapse on the way home, so an outward pass has to be safe at the smallest the total can be. See WormholeSystems ([rolling.ts:1-14](https://github.com/wormholesystems/wormholesystems/blob/bb40d50b039f714785e7e05cc5e3e30cdc5ec64a/frontend/src/lib/map/rolling.ts#L1-L14)), Nexum ([rollPlanner.ts:14-23](https://github.com/GQuantrill/eve-nexum/blob/3266d1a79b30ca98a7857be8f4ca806a7eb9ac7c/web/src/utils/rollPlanner.ts#L14-L23)) and WH-roller-beta ([README](https://github.com/BIGMOS/WH-roller-beta/blob/b4686b3896d034f4fc55a14fdd9eb2ab976de261/README.md)).

## Correcting, sharing and keeping passes

- **Who may.** Anyone who can edit the map, for anyone's pass, in all tools that allow changes. I found none that limits a correction to the pass's own pilot, except HOLR's hot-or-cold question, which goes to the pilot's account ([ships.rs:125-146](https://github.com/eve-forge/holr/blob/53f724ed64024e918be885d51d4bbfa6153ad515/src/ships.rs#L125-L146)).
- **Removing.** Pathfinder strikes a pass out and can bring it back ([connection_info.js:985-1045](https://github.com/goryn-clade/pathfinder/blob/e892ac9b129220eaeda22d57137f5c819b2355a4/js/app/ui/module/connection_info.js#L985-L1045)). WormholeSystems undoes adding, editing and removing ([jumps.rs:300-330](https://github.com/wormholesystems/wormholesystems/blob/bb40d50b039f714785e7e05cc5e3e30cdc5ec64a/src/maps/jumps.rs#L300-L330)). Nexum's log can only be cleared as a whole. Wanderer has neither adding nor removing.
- **Two edits at once.** HOLR refuses a correction made from an outdated mass ([maps.rs:2636-2665](https://github.com/eve-forge/holr/blob/53f724ed64024e918be885d51d4bbfa6153ad515/src/maps.rs#L2636-L2665)), and Nexum a plan saved from an outdated one ([PR 860](https://github.com/GQuantrill/eve-nexum/pull/860)). Both lean on a server.
- **How long.** In Pathfinder, WormholeSystems and Nexum, passes go when their connection is deleted. Wanderer deletes passes a week after their last change ([map_garbage_collector.ex:14-27](https://github.com/wanderer-industries/wanderer/blob/6546bf270f4825aeae8777609c2ec3ceafe61efb/lib/wanderer_app/map/map_garbage_collector.ex#L14-L27)). LGI.tools keeps only a total and at most 128 readings of it ([connection-mass.ts:13-44](https://github.com/StorminRH/lgi-tools/blob/b0bfeff3a86f1eb72c04e0bee06e9c834ee3093b/src/data/maps/connection-mass.ts#L13-L44)).
- **Hidden ships.** Tripwire lets a character hide its ship, or itself, on the chain ([occupants.php:30-46](https://bitbucket.org/daimian/tripwire/src/a9c49177eb4f695497d26103bc632a496ee08b2d/public/occupants.php#lines-30:46)). Its mass panel still lists that character's name and ship: neither the query nor the panel looks at the setting ([query](https://bitbucket.org/daimian/tripwire/src/a9c49177eb4f695497d26103bc632a496ee08b2d/public/mass.php#lines-20), [panel](https://bitbucket.org/daimian/tripwire/src/a9c49177eb4f695497d26103bc632a496ee08b2d/app/js/dialogs/mass-dialog.js#lines-88:95)).

## What users complain about and ask for

| Wish or complaint | Where |
| --- | --- |
| Mark a pass hot or with a Higgs Anchor; without it the count is "functionally useless" for rolling | Pathfinder [#688](https://github.com/exodus4d/pathfinder/issues/688) (open since 2018), [#676](https://github.com/exodus4d/pathfinder/issues/676); Wanderer [#363](https://github.com/wanderer-industries/wanderer/issues/363) (open; editing a mass [came in v1.99.0](https://github.com/wanderer-industries/wanderer/blob/6546bf270f4825aeae8777609c2ec3ceafe61efb/CHANGELOG.md), a hot button didn't) |
| Set that after the jump, and add a mass of one's own | Tripwire [post 208](https://forums.eveonline.com/t/tripwire-signature-mapping-tool/6024/208) |
| Enter and edit passes by hand, as automatic ones are only estimates. One request also wants each pass to say whether it made the hole reduced or critical, and the least and most that can be left from ±10% | Pathfinder [#449](https://github.com/exodus4d/pathfinder/issues/449), [#709](https://github.com/exodus4d/pathfinder/issues/709) |
| A lower mass for a heavy interdictor with its bubble up | Pathfinder [#709](https://github.com/exodus4d/pathfinder/issues/709) |
| A mass of one's own for a ship, kept for next time | WHMapper [#184](https://github.com/pfh59/eve-whmapper/issues/184), [#233](https://github.com/pfh59/eve-whmapper/issues/233) (closed without it) |
| Two connections between the same systems share one state | WormholeSystems [#7](https://github.com/wormholesystems/wormholesystems/issues/7) (closed) |
| The count and the reported state contradict each other on screen | Nexum [PR 531](https://github.com/GQuantrill/eve-nexum/pull/531) |
| Logged mass lowered only the best case, so a hole marked stable looked safer than it was | Nexum [PR 892](https://github.com/GQuantrill/eve-nexum/pull/892) |
| Mass logging broken or turned off | Tripwire posts [139](https://forums.eveonline.com/t/tripwire-signature-mapping-tool/6024/139) and [142](https://forums.eveonline.com/t/tripwire-signature-mapping-tool/6024/142); Pathfinder [#822](https://github.com/exodus4d/pathfinder/issues/822) |

## What this suggests for Polarized

All inferred, for the tickets to weigh.

- **Keep each report with the count at that time** ([#782](https://github.com/arrglarks/polarized/issues/782)). A floor of 50% or 90% of the nominal total is simpler, but is wrong as soon as a pass was missed or the hole isn't exactly nominal.
- **Decide whether a count is complete** (#782). It makes the difference between 800–1,000 and 180–1,100 above, and no tool lets a member say "we saw this hole fresh, and nobody else uses it".
- **Let a pass be corrected after the jump, with one click for hot or Higgs** ([#783](https://github.com/arrglarks/polarized/issues/783)). Switches set beforehand are the one approach users report as failing. A hull alone is the least a ship can weigh, apart from the interdictors above, so a count from hulls alone errs towards too much left.
- **Keep "assumed" and "stated" apart in a pass** ([#781](https://github.com/arrglarks/polarized/issues/781)), as Wanderer and HOLR do. Then a better assumption can still change old passes, and the screen can say which are guesses.
- **Don't count a jump silently when it could be either of two connections** ([#780](https://github.com/arrglarks/polarized/issues/780)). Ruling one out by the ship's mass comes first.
- **Show the ship being tried out apart from what is left** ([#784](https://github.com/arrglarks/polarized/issues/784)), given the confusion in Pathfinder.
- **A pasted fit is a cheap way to an exact mass** (#783): two SDE attributes and no permission.

## Questions this raises

Not asked in #780 to #784 yet:

1. A member enters a pass by hand that the app also saw, or sees later. Are they one pass, and how does the app tell?
2. Does a mass report count as made before or after a pass from about the same time, when the pass reaches the map late?
3. What does the app show for a hole that regains mass: no estimate, or one that allows for it?
4. Can a member say that the count is complete, or that it isn't?
5. Can the ship's mass rule out a connection or signature that is too small for it, when a jump could have gone through several?
