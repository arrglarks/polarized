# How wormhole mass works in the game

Research for [#778](https://github.com/arrglarks/polarized/issues/778), on the map [#777](https://github.com/arrglarks/polarized/issues/777). Read on 2027-01-01. It decides nothing.

**How each claim is known.** Every fact carries one of these:

- **CCP data**: read from CCP's Static Data Export (SDE), build 3857798 of 2026-12-17, or from ESI.
- **CCP words**: a dev blog, patch notes, or a post by a CCP employee. Old posts can be out of date, so the year is given.
- **Players**: measured or reported by players, or how their tools model it.
- **Unsure**: sources disagree, or nothing settles it.
- **Inferred**: my conclusion from the others.

Masses are in kg. "Nominal" is the total mass the SDE gives for a hole type; "real" is the total one hole actually has. Nothing was tested in the game.

## Summary

| Question | Answer | How sure |
|---|---|---|
| How far does the real total differ from the nominal one? | Up to 10% either way. CCP has never given a number that I could find. | Players |
| When does the game show reduced and critical? | Under 50% and under 10% left | The game's own text, seen in players' screenshots and quotes |
| Share of the real or the nominal total? | Real, in players' guides and tools, but nobody shows a test. | Unsure |
| Does the ship that takes more than is left get through? | Yes, and the hole collapses behind it | CCP words (2012), players since |
| What counts towards a ship's mass? | Hull, active propulsion module, online plates, Higgs anchor, active mass entanglers. Nothing carried. | CCP data for what changes mass; players for what the hole counts |
| Is max jump mass checked against the same mass? | Yes, since February 2020 at the same moment too | CCP words (2017) for the rule; players for the moment |
| Does a hole regain mass? | Only the eight frigate-sized types | CCP data |
| Does a K162 share one total with its other end? | Yes | CCP words, not said of K162 by name |
| Ship masses in the SDE? | `mass` in `types.jsonl`, for all 589 ship types. `sde-import` reads that file already, but not the field. | CCP data |

## The hole

### Nominal total and max jump mass

**CCP data.** Two attributes of the hole type, in `typeDogma.jsonl`: `wormholeMaxStableMass` (1383, "The maximum amount of mass a wormhole can transit before collapsing") and `wormholeMaxJumpMass` (1385, "The maximum amount of mass that can transit a wormhole in one go"). `sde-import` reads both (`crates/sde-import/src/lib.rs:80-81`). All 102 hole types in our bundled data (build 3787317) have the same masses in the newest build.

They do change: CCP raised the max jump masses in 2021 ([patch notes 19.02][pn1902]: "Medium" 20m to 62m, "Large" 300m to 375m, "Extra Large" 1.35b/1.8b to 2b) and the "base mass stability" of the holes inside Pochven from 100,000,000 to 750,000,000 in September 2026 ([patch notes 24.01][pn2401]).

### How far the real total varies

**Players: 10% either way**, fixed when the hole spawns. The EVE University wiki says "each wormhole at its birth gets total mass limit which is within range from 90% to 110%" ([Wormhole attributes][uniattr]). Forum posts from 2012 on and current calculators ([eve-devoter][devoter], [Nexum][nexum]) use the same number.

- **CCP gives no number.** The SDE has no attribute for it. CCP's only wording that hints at it is "base mass stability" above. In 2018 a CCP designer wrote that the game could "make mass limits explicit and visible" but doesn't ([CCP Rise][rise]).
- **One case CCP looked at fits 10%.** In 2010 a player put about 3.6 billion through an H296 and it stayed open. A CCP director answered "your calculations are off and there is nothing wrong" ([CCP Explorer][explorer]). The player took the nominal total to be 3.0 billion, as many old guides do; the SDE says 3.3, and 10% more is 3.63.
- **Some players report more.** In a 2012 thread: 18%, 25%, and 20% from a support ticket at second hand ([thread][limits]). CCP answered that the holes' numbers hadn't changed, and that a fix had made the info window slower to update, which "may explain at least some" of it. A count that misses someone else's pass looks the same.
- **How it is spread within the 10%** is unknown. eve-devoter says an even spread "is believed".

### Reduced and critical

**The game's own text** in the info window is "Mass Stability: More than 50% remaining", "Less than 50% remaining" and "Less than 10% remaining". The first two are in client screenshots on the wiki ([one][shot50], [two][shot100]); the third I have only as the wiki's quote ([Wormholes][uniwh]). CCP simplified these messages in [patch notes 23.01][pn2301] without listing them. This matches **Mass reduced** and **Mass critical** in `GLOSSARY.md`.

What happens at exactly 50% or 10% isn't known. An old wiki page says 45% instead of 50% ([draft page][dama]); it predates today's text.

**Real or nominal total: unsure.**

- For the real total: guides say "of its total mass left", and eve-devoter's solver works with the real one (reduced means more than half of *this* hole's total has passed). It publishes no data for that.
- For the nominal one I found no source at all.
- One count fits neither: in 2013 a player's 2 billion hole wasn't reduced after half had passed, so it should have held at least 2.0 billion, yet such holes twice collapsed by 1.85 billion, "making it seem like the 50% limit can still vary [...] but not being connected to the total mass" ([thread][survey]). Passes they didn't see, or the lag below, would explain it too.
- **How to tell them apart (inferred):** with fresh holes whose passes are all known, note the mass passed when reduced first shows. For a nominal 2 billion, the real-total model puts that between 0.9 and 1.1 billion; the nominal one between 0.8 and 1.2 billion.
- **What it means for a range (inferred):** from the state alone, the real-total model covers both. With nominal total N, reduced means between 0.09 N and 0.55 N left; critical, more than 0 and up to 0.11 N. Combining a state with the mass counted so far gives tighter bounds, and those are only right if the real-total model is.

**The state can lag.** CCP in 2012: the info window "was never intended to be robustly real-time", the delay being "on the order of seconds or at the most minutes" ([CCP Greyscale][limits]). So a report made right after a jump can be one pass behind. I found nothing newer on this.

### The pass that takes more than is left

**CCP words, 2012:** CCP Greyscale calls it the "'Last ship always gets to jump' mechanic" that lets players "squeeze through *significantly* more mass than is technically available" ([post 39][limits]). Players say the same today: "a ship is not blocked from jumping by the hole having not enough remaining mass. The wormhole collapses after that ship completes the jump" ([eve-devoter][devoter]). The pilot then sees "As you pass through the wormhole you realize that it collapses behind you" ([wiki][uniwh]).

So any hole that is still open lets through one more ship of up to its max jump mass. What is at stake is the way back.

**Several ships at once:** the ones that come after the last one are refused. In 2012 a dreadnought that jumped after its fleet was counted first, and three quarters of the fleet were "spat back out". CCP: "jump requests are not completed strictly in the order they were requested" ([same thread][limits]). Another player reports being refused in 2023 ([thread][rolling]). A refused jump shouldn't count: "Obviously mass should not be decreased on a denied jump" ([CCP Prism X, 2013][prism], answering a report that it did).

### Regaining mass

**CCP data.** `wormholeMassRegeneration` (1384, "The amount of mass a wormhole regenerates per cycle") is 3,000,000,000 for A009, C008, E004, G008, L005, M001, Q003 and Z006, and 0 for every other type that has it. Those eight are the frigate-sized types: max jump mass 5,000,000, nominal total 3,000,000,000. So each cycle gives back a whole nominal total.

**CCP words:** they are "the first wormhole connections in EVE to regenerate mass over time [...] collapsing these wormholes will be nearly impossible" ([2014][known]). Of all others: "a wormhole's mass budget does not regenerate" ([2009][dark]).

**How long a cycle is: unsure.** Nothing in the SDE says. Players guess 15 minutes ([2021][small]) or an hour ([2016][frig], with one hole seen going from critical back to reduced). The wiki's table has 500,000 t a day and a total of 1,000,000 t for E004, which isn't what the SDE has now.

### K162

**CCP data:** the K162 type has no mass attributes at all. **CCP words:** "A wormhole may be a two-way street but every passage deducts from the overall budget" ([2009][dark]), so there is one budget for both directions. No CCP text names K162 in this. Every player guide and tool counts both directions against the total of the other end's type. One player in 2013 saw the two sides show different states ([thread][survey]), which the lag above may explain.

## The ship

### Which mass is checked

**Players:** "The Mass listed in the fitting window is counted. Nothing else." ([2022][restr]) No CCP text says it this plainly.

- **Max jump mass uses it too.** CCP support in 2017, as quoted by the player who asked: "by design, no ship with mass greater than the single jump mass allowed should ever be able to go through a wormhole" ([thread][frig2]). That plates count here too is players' word: the wiki lists only "Unplated Nestors" as fitting a medium hole.
- **Exactly the limit probably fits.** A Nestor weighs 20,000,000, and players said it fits through holes with the old limit of 20,000,000 ([2019][c1]).
- **Both are taken at one moment, since February 2020.** Before, the limit was checked when the pilot pressed jump and the mass taken off a moment later, so switching a module on in between put more through. Players found this gone in February 2020, and say mass is now that at the press of the button ([thread][change], [later summary][small]). CCP's patch notes don't mention it.
- **Mass isn't the only limit.** Supercarriers (1.60 to 1.78 billion) are lighter than the 2 billion limit of the largest holes, but can't pass: CCP gave those holes "additional restrictions to continue to bar super capitals" ([2021][qol]). Titans are over the limit anyway. Their SDE groups are 659 and 30.

### What changes a ship's mass

**CCP data.** I searched every effect in `dogmaEffects.jsonl` and `dbuffCollections.jsonl` for changes to mass (attribute 4) or to what a module adds to it (796), then listed the types with those effects. For a ship members can fly, this is all of it:

| What | Change | When |
|---|---|---|
| Propulsion module, 1MN or 5MN | +500,000 | While active |
| 10MN or 50MN | +5,000,000 | While active |
| 100MN or 500MN | +50,000,000 | While active |
| 10000MN or 50000MN | +500,000,000 | While active |
| Armour plate, 1600mm | +2,250,000 to +3,750,000 | While online |
| Armour plate, 800mm / 400mm / 200mm / 100mm | up to +1,450,000 / 375,000 / 150,000 / 37,500 | While online |
| Armour plate, 25000mm (capital) | +68,000,000 to +88,000,000 | While online |
| Higgs anchor rig, every size | +100% | Always |
| Zero-Point Mass Entangler | -80% each, with stacking penalty | While active |
| Siege, triage and industrial cores | x10 | While active |
| The Rorqual's PANIC burst | Raises mass; the amount wasn't looked up | While active |

- **Propulsion modules** add the same in every version, afterburner or microwarpdrive, faction or not. The effects that apply it (6730, 6731) have no readable modifiers in the SDE; the attribute's description says "Attribute for adding mass to a ship via an afterburner or MWD", and players measure the same amounts.
- **Oversized modules are common.** A cruiser with a 100MN afterburner goes from about 15 to 65 million; with a Higgs anchor as well, 130 million.
- **The Higgs anchor doubles everything, the running propulsion module too.** The SDE adds first and applies percentages afterwards. Players' numbers agree: a Praxis (hull 87,000,000) weighs 174,000,000 with the module off and 274,000,000 with it on ([2023][rolling]).
- **Entanglers** stack with the usual penalty: three on a Broadsword with a Higgs anchor give 993,701 by that formula, and a player reports 993,700 ([2021][small]). Only heavy interdictors and the Odysseus can fit them.
- **Plates weigh less** with the pilot's skills (Armor Layering 5% a level, Advanced Armor Layering 2% a level), on hulls with a bonus (Oneiros, Eris, Exequror Navy Issue, Catalyst Navy Issue, Megathron Navy Issue, Talos Navy Issue, Cybele, Shapash) and with the Proteus subsystem Augmented Plating (-37.5%). Mutated plates vary from x0.55 to x1.45. So the same fit weighs differently for two pilots.

**What doesn't change it:**

- **A heavy interdictor's bubble.** It did until October 2018, when CCP "Removed reduction to mass" and added the entangler instead ([patch notes][oct18]). Older guides still describe bubbles. Today's Warp Disruption Field Generators have a mass change of 0.
- **Strategic cruiser subsystems.** They have a mass of their own in the SDE, but no effect adds it to the ship. Only the old, unpublished ones had one. The fitting tool Pyfa doesn't add it either.
- **Bastion and entosis links.** Neither touches mass. CCP's descriptions also say a ship can't jump while they run; the wiki says a marauder in bastion can go through a wormhole. Unsure, and it makes no difference to the mass.
- **Cargo, by players' word:** a freighter with a Keepstar in its hold went through an XL hole without collapsing it ([2023][attr]).
- **Fuel and ships in a bay: unsure,** but likely the same as cargo. "Nothing else" above would cover them, and no effect in the SDE adds them. I found no test.
- **Wormhole system effects, implants and boosters:** none in the SDE changes mass.

Whether a ship in siege, triage or an industrial core can jump at all, I didn't settle. At ten times its mass a capital fits no hole.

### What this means for an assumed mass (inferred)

The app knows the hull only. What a pass can really weigh, for some hulls:

| Hull | Hull mass | Propulsion module on | Higgs anchor | Both |
|---|---|---|---|---|
| Megathron | 98,400,000 | 148,400,000 | 196,800,000 | 296,800,000 |
| Broadsword, 50MN | 15,000,000 | 20,000,000 | 30,000,000 | 40,000,000 |
| Broadsword, 100MN | 15,000,000 | 65,000,000 | 30,000,000 | 130,000,000 |
| Revelation, 10000MN | 1,290,000,000 | 1,790,000,000 | 2,580,000,000 | 3,580,000,000 |

Plates come on top. Entanglers go the other way: a heavy interdictor's pass can weigh less than a frigate's. What a fit adds is often more than the 10% by which the hole varies.

## Ship masses in the SDE

**CCP data.** The source is the JSONL export that `sde-import` already uses ([download][sde]).

- **Field:** `mass`, at the top level of each line of `types.jsonl`. It is not among the attributes in `typeDogma.jsonl`, though the attribute `mass` (4) exists.
- **Coverage:** all 589 types of category 6 (ships), 430 of them published, have one. All are whole numbers, from 5,000 (Zephyr) to 2,400,000,000 (Avatar, Molok). None is missing or 0.
- **It is the bare hull, and the game's own number.** ESI's `/universe/types/` gives the same for the four I compared. CCP's patch notes of September 2026 list the same masses for marauders and black ops ([24.01][pn2401]), for example Golem 125.6 million and Widow 113.3 million.

| Ship | Type | `mass` | Same in ESI |
|---|---|---|---|
| Raven (battleship) | 638 | 99,300,000 | Yes |
| Nestor (battleship) | 33472 | 20,000,000 | Not compared |
| Broadsword (heavy interdictor) | 12013 | 15,000,000 | Yes |
| Capsule | 670 | 32,000 | Yes |
| Orca | 28606 | 150,000,000 | Not compared |
| Revelation (dreadnought) | 19720 | 1,290,000,000 | Yes |
| Archon (carrier) | 23757 | 1,260,000,000 | Not compared |

**Would `sde-import` have them?** Yes, without a new file. It streams `types.jsonl` (lib.rs:143) and already writes a `t` line with the name of every ship type, capsules included (lib.rs:66, 232). Its `TypeRow` (lib.rs:797) has only the ID, group and name, so the mass is read past and dropped. It would take one more field there and one in the data file.

**Masses change with patches.** In September 2026 all marauders got 20% lighter and black ops 25%. An Orca weighed 250,000,000 in [CCP's 2014 blog][known] and weighs 150,000,000 now. So a count worked out from the ship type would change when the static data does, and members on different versions of the app would count differently.

## What nothing settles

1. Whether 50% and 10% are of the real or the nominal total.
2. Whether 10% really is the limit, and how totals are spread within it.
3. How often a frigate-sized hole regains mass.
4. Whether ships in a bay, or fuel, count. Likely not.
5. How long the info window lags today.

The first two could be measured: fresh holes, every pass known, masses read from the fitting window, and the info window read after each.

## Questions for later tickets

1. Supercarriers fit by mass but are barred. Does the "fits" answer need a rule by ship group? (#782)
2. Do the eight types that regain mass get an estimate at all? Each cycle can wipe the whole count, and nobody knows when one comes. (#782)
3. How long after the last pass does a mass report count as made after it, given the lag? (#782)
4. Does a pass keep the mass it was counted with, so that a static data update doesn't change old counts? (#781)
5. Which choices cover a fit: the module's size matters as much as whether it is on, and a Higgs anchor doubles both. Is "the mass shown in the fitting window" the exact mass to ask for, with the propulsion module as it was at the jump? (#783)
6. Jumps that come close together aren't counted in order. Does the count depend on order anywhere? (#780, #782)

## Method

The SDE zip (SHA-256 `365d4707…5633f5e`) was downloaded and read with throwaway scripts outside the repo. Our code is that of `cb4cff18`. Forum pages from before 2017 were read on eve-search.com and the Internet Archive, since CCP's old forum no longer answers. Reddit refused automated reading, so its threads on this are missing here. Pyfa's [`effects.py`][pyfa] served as a second reading of the effects.

[attr]: https://forums.eveonline.com/t/what-does-the-mass-attribute-actually-do/423047
[c1]: https://forums.eveonline.com/t/c1-mass-limit/153669
[change]: https://forums.eveonline.com/t/changes-to-wh-mass/221528
[dama]: https://wiki.eveuniversity.org/User:Dama_arishe/Wormholes_100
[dark]: https://www.eveonline.com/news/view/the-darkness-at-the-end-of-the-tunnel
[devoter]: https://eve-devoter.com/
[explorer]: https://eve-search.com/thread/1407675-0
[frig]: https://eve-search.com/thread/480020-1/page/1
[frig2]: https://forums.eveonline.com/t/is-there-a-way-to-collapse-a-frig-wh/40152
[known]: https://www.eveonline.com/news/view/into-the-known-unknowns
[limits]: https://eve-search.com/thread/64131-1/page/all
[nexum]: https://eve-nexum.com/guides/rolling/
[oct18]: https://www.eveonline.com/news/view/patch-notes-for-october-2018-release
[pn1902]: https://www.eveonline.com/news/view/patch-notes-version-19-02
[pn2301]: https://www.eveonline.com/news/view/patch-notes-version-23-01
[pn2401]: https://www.eveonline.com/news/view/patch-notes-version-24-01
[prism]: https://web.archive.org/web/20180911115758/https://forums-archive.eveonline.com/message/3976880/
[pyfa]: https://github.com/pyfa-org/Pyfa/blob/master/eos/effects.py
[qol]: https://www.eveonline.com/news/view/quality-of-life-updates
[restr]: https://forums.eveonline.com/t/wh-mas-restriction-question/352489
[rise]: https://forums.eveonline.com/t/update-on-hics-and-wormholes/107871
[rolling]: https://forums.eveonline.com/t/wormhole-rolling/429682
[sde]: https://developers.eveonline.com/static-data/eve-online-static-data-latest-jsonl.zip
[shot100]: https://wiki.eveuniversity.org/images/7/77/Wormhole_Text_Reliable_Lifetime_Expired.png
[shot50]: https://wiki.eveuniversity.org/images/0/0a/Wormhole_info.png
[small]: https://forums.eveonline.com/t/rolling-small-ship-wormholes/316097
[survey]: https://web.archive.org/web/20180922231303/https://forums-archive.eveonline.com/topic/191523/
[uniattr]: https://wiki.eveuniversity.org/Wormhole_attributes
[uniwh]: https://wiki.eveuniversity.org/Wormholes
