# How EVE's autopilot weighs shorter, safer and less secure routes

Research for [#599](https://github.com/arrglarks/polarized/issues/599) (parent map [#598](https://github.com/arrglarks/polarized/issues/598)). Researched 2026-12-27, against the bundled static data (SDE build 3787317, 2026-12-07).

## Evidence

Each finding is marked:

- **(CCP)**: documented by CCP in its developer docs, support pages, patch notes or ESI's OpenAPI spec.
- **(ESI)**: seen in answers from the live ESI route endpoint on 2026-12-27. Reproducible, but not promised.
- **(code)**: read in a tool's source code, at the commit linked.
- **(data)**: read from `crates/sde/data/static.tsv`.
- **(community)**: a player or a community wiki says so, nothing more.
- **(inference)**: my reading. **(unknown)**: nothing found settles it.

Nothing here was checked in the EVE client itself.

## Short answers

| Point | Answer |
|---|---|
| Rule | Lowest total cost, where each jump costs an amount set by the security of the system it **enters** **(CCP)**. |
| Shorter | Every jump costs 1 **(CCP)**. |
| Safer | High 0.9, low *p*, null 2*p* **(CCP)**. |
| Less secure | Low 0.9, high *p*, null 2*p* **(CCP)**. It prefers **low-sec**, and null-sec is its worst space, not its best. |
| Security penalty | *p* = e^(0.15 × penalty), penalty 0 to 100, default 50 in the client, so *p* ≈ 1808 **(CCP)**. |
| High, low, null | ≥ 0.45, between 0.0 and 0.45, ≤ 0.0, on the unrounded value **(CCP)**. |
| Low against null | Both Safer and Less secure count one null-sec system as two of the next worse kind **(CCP)**. |
| Zarzakh | The client's autopilot no longer routes **through** it, since September 2024 **(CCP)**. **ESI still does (ESI)**. Leaving by another gate than the one you came in by takes 6 hours **(CCP)**. |
| Pochven | Null-sec, with gates only among its own 27 systems **(CCP, data)**. |
| Thera and J-space | Counted as null-sec when a connection leads there **(ESI)**. No gates. |
| Avoided by default | Zarzakh **(CCP)** and Jita **(CCP in 2008, community in 2026)**, both only on the player's editable avoidance list. |
| Other mappers | A wormhole jump costs what its far system costs, never more or less. Safer avoids J-space as it avoids null-sec **(code)**. |

## 1. The rule behind each preference

CCP's [route calculation guide](https://developers.eveonline.com/docs/guides/route-calculation/) ([source](https://github.com/esi/esi-docs/blob/a7d5ffc555711dd7a8a76f8c5e38c6bceed5abe3/docs/guides/route-calculation.md), first published October 2025) gives the cost functions as code, for Dijkstra's algorithm. It introduces them with "EVE Online provides three distinct cost function modes" and says ESI "closely matches the in-game route planner behavior" **(CCP)**.

Cost of a jump, by the system it enters, with *p* = e^(0.15 × penalty):

| Entered system | Shorter | Safer | Less secure |
|---|---|---|---|
| High (≥ 0.45) | 1 | 0.9 | *p* |
| Low (> 0.0, < 0.45) | 1 | *p* | 0.9 |
| Null (≤ 0.0) | 1 | 2*p* | 2*p* |

The starting system costs nothing. The destination does, but the same for every route, so it changes no choice.

### What the penalty slider does

The same guide: a value from 0 to 100, "In-game uses a default value of 50" **(CCP)**. It has no effect on Shorter. For Safer, the longest all-high-sec detour worth taking to skip one low-sec system is about *p* / 0.9 jumps:

| Penalty | 0 | 10 | 20 | 30 | 50 | 100 |
|---|---|---|---|---|---|---|
| *p* | 1 | 4.5 | 20 | 90 | 1808 | 3.3 million |
| Detour, in jumps | 1 | 5 | 22 | 100 | 2009 | 3.6 million |

No route in New Eden is 2000 jumps long, so from the default upwards the slider makes no practical difference **(inference)**. In effect the default means: fewest bad systems first, a null-sec one counting double, then fewest jumps. Jita to Amarr shows it: 11 jumps with one low-sec system up to penalty 20, 34 jumps all in high-sec from 25 to 100 **(ESI)**.

Two consequences at the default:

- One null-sec system and two low-sec systems cost the same, so equally cheap routes can differ in length. Which one the client then picks is **(unknown)**.
- At penalty 0 Safer still leans slightly to high-sec (0.9 against 1), and null-sec still costs 2. So it isn't the same as Shorter, although players describe the slider's left end [that way](https://forums.eveonline.com/t/autopilot-route-planner-settings/327685) **(community)**.

### "Less secure" means low-sec

CCP's guide says it "prefers low-security space" **(CCP)**. The [EVE University wiki](https://wiki.eveuniversity.org/Star_Map) says it "stays in 0.4 and below where possible" **(community)**, which reads as low-sec and null-sec alike. The formula says otherwise: null-sec costs twice as much as high-sec.

At the default penalty, with Zarzakh avoided, in jumps (high / low / null systems entered) **(ESI, and the same from the formula over our data)**:

| From, to | Shorter | Safer | Less secure |
|---|---|---|---|
| Jita, Hek | 9 (5/4/0) | 19 (19/0/0) | 9 (5/4/0) |
| Dodixie, Rens | 10 (7/3/0) | 14 (14/0/0) | 27 (6/21/0) |
| Jita, 1DQ1-A | 42 (14/3/25) | 69 (46/12/11) | 67 (4/52/11) |

## 2. ESI's route endpoint

The [current spec](https://esi.evetech.net/meta/openapi.json?compatibility_date=2026-12-01) and the older one differ in shape **(CCP)**:

| | Since compatibility date 2025-09-30 | Before |
|---|---|---|
| Call | `POST /route/{origin_system_id}/{destination_system_id}` | `GET /route/{origin}/{destination}` |
| Preference | `preference`: `Shorter` (default), `Safer`, `LessSecure` | `flag`: `shortest` (default), `secure`, `insecure` |
| Penalty | `security_penalty`, 0 to 100, default 50 | None |
| Avoid | `avoid_systems`, up to 1000 | `avoid`, up to 100 |
| Extra links | `connections`, up to 1000, **one-way** `{from, to}` | `connections`, up to 100 pairs |
| Answer | `{"route": [system IDs]}` | A bare list of system IDs |
| Rate limit | 3600 tokens per 15 minutes, not cached | Not checked |

The old `swagger.json` answers 404, but the old `GET` call still works **(ESI)**.

What the current endpoint does **(ESI)**:

- **It follows the published formula.** 120 random gate routes, 40 for each preference, at penalties from 0 to 100: every one had exactly the lowest cost the formula gives over the bundled gates. This checks the endpoint and the bundled gate graph at once.
- **It goes through Zarzakh.** Turnur to G-0Q86 is 2 jumps, and 27 with Zarzakh in `avoid_systems`. 40 of the 120 routes went through it. The client's autopilot doesn't do that (§4).
- **Connections cost what the system they enter costs.** With Jita – J105443 – Amarr as extra connections, Shorter and Less secure take the 2 jumps. Safer takes 34 jumps through high-sec at the default penalty, and the 2 jumps at penalty 0. Thera behaves the same. A direct Jita – Amarr wormhole is taken by all three.
- **The origin and the destination are never avoided**, even when listed in `avoid_systems`.
- **No route** is a 404 with "No route found", as from Pochven to Jita. A route to the same system is that one system, 0 jumps.

The old call uses other weights: 1 for a wanted system and 50,000 for any other, with low-sec and null-sec alike in both `secure` and `insecure` ([esi-routes source](https://github.com/esi/esi-routes/blob/5b1e117967bec8520f10a722c1f6363c42459a19/esi_routes/dijkstra.py#L12-L41)) **(code)**. Its gate data is out of date too: it lacks the Kassigainen – Pakhshi gate, so its secure Jita to Amarr is 45 jumps instead of 34 **(ESI)**.

## 3. High, low and null

CCP's [system security guide](https://developers.eveonline.com/docs/guides/system-security/) ([source](https://github.com/esi/esi-docs/blob/a7d5ffc555711dd7a8a76f8c5e38c6bceed5abe3/docs/guides/system-security.md)) **(CCP)**:

- High-sec is ≥ 0.45, which shows as 0.5 or more. Low-sec is above 0.0 and below 0.45. Null-sec is 0.0 or less.
- The client shows one decimal, rounded normally, with one exception: anything between 0.0 and 0.05 shows as **0.1**, never 0.0. So a low-sec system never looks like null-sec.

In `static.tsv` **(data)**:

- Security is stored unrounded, mostly with six decimals, as in the SDE.
- **Around 0.5**: 119 systems lie between 0.45 and 0.5 and are high-sec shown as 0.5, from Pemene (0.450192) up. The highest low-sec system is Neziel (0.448944). Comparing with 0.5 unrounded would get all 119 wrong.
- **Just above 0.0**: 13 systems lie between 0.0 and 0.05 and are low-sec shown as 0.1, from Hophib (0.029147) up. Plain rounding would turn them into 0.0.
- **Just below 0.0**: the closest null-sec system with a class is WPV-JN (-0.000393). It would show as 0.0 but is null-sec. No system is exactly 0.
- For every system the unrounded limits and the limits on the shown value agree.
- **The class column agrees with the limits but has gaps.** 160 systems with gates have no class: all 106 of Syndicate (null-sec), all 53 of Exordium (security 1.0) and Zarzakh. So routes need the security status, not the class.

## 4. Special systems

### Zarzakh

- **Gates**: Turnur, Alsavoinon (both low-sec), G-0Q86 and H-PA29 (both null-sec) **(CCP, [support page](https://support.eveonline.com/hc/en-us/articles/11158425410716-Zarzakh); data)**. Its security is -1.0, and it has no class **(data)**.
- **Autopilot**: "Autopilot will no longer route a player through Zarzakh", [patch notes 22.01](https://www.eveonline.com/news/view/patch-notes-version-22-01), 9 September 2024 **(CCP)**. Before that, from November 2023, it was only on the default avoidance list, and not added for players with a list of their own ([Havoc notes](https://www.eveonline.com/news/view/havoc-expansion-notes)) **(CCP)**.
- **Emanation lock** **(CCP, support page and patch notes 22.01)**:
  - Entering by a stargate locks you to that gate for 6 hours. Until then you can leave only by it.
  - Leaving gives no lock. Entering again by any gate replaces the old lock and starts a new 6 hours.
  - The Deathless Shipcaster, a clone jump and a pod death always get you out. Without a lock you can leave by any gate.
  - From inside, the autopilot takes the lock into account and won't use a gate you can't.
- **Who gets in**: subcapital ships and the Orca. Pilots not enlisted with the pirate factions pay a toll by ship mass **(CCP, support page)**.
- **As a destination or a start**: the notes only rule out going *through* it. Whether the client still plots a route *to* it is **(unknown)**. ESI does both.
- **How much it matters**: over the bundled gates, 149 of 400 random gate routes would be shorter through Zarzakh, by up to 31 jumps **(data)**. An unfiltered search gives wrong answers all the time.

Whether a wormhole can lead into or out of Zarzakh was not looked into.

### Pochven

- 27 systems, all at -1.0 with class 25, joined by 30 gates among themselves and none to anywhere else **(data)**. Reached by wormholes or filaments ([support page](https://support.eveonline.com/hc/en-us/articles/360017005339-Triglavian-Space)) **(CCP)**. The formula counts them as null-sec.
- Its three Home systems, Archee, Kino and Niarja, need a standing of 6.0 with the Triglavians to enter by gate; Border and Internal ones are open to all **(CCP, same page)**. The gate data doesn't show this.

### Thera and J-space

- No gates. Thera and all 2,597 J-code systems have security -0.99 **(data)**.
- "The Autopilot will not be able to plot a route to any destination while located in wormhole space" ([support page](https://support.eveonline.com/hc/en-us/articles/203273861-Can-t-set-route-to-destination)) **(CCP)**. So the client has no rule for wormholes to copy. What the formula makes of them is in §2.

### Exordium and other gates

- **Exordium**, the starter region, hangs on one two-way gate, Manifest – Yulai ([support page](https://support.eveonline.com/hc/en-us/articles/27939780240924-Exordium-Starter-Space)) **(CCP, data)**, so no route passes through it. The four one-way shipcasters into it are not gates and not in the data.
- **Samanuni – Athounon** once worked only while the Caldari held Athounon and was off the autopilot. It has been permanent, and Samanuni off the autopilot's blacklist, since November 2023 ([patch notes 21.06](https://www.eveonline.com/news/view/patch-notes-version-21-06)) **(CCP)**. It is in the data as an ordinary gate.

### What the autopilot avoids by default

- **The avoidance list** holds systems, constellations and regions, and has its own on/off option. CCP: the autopilot acts "as if the system isn't even there" and gives no route rather than one through it ([dev blog, 2008](https://www.eveonline.com/news/view/the-jita-conundrum)) **(CCP)**. An avoided system can still be the destination ([wiki](https://wiki.eveuniversity.org/Autopilot_avoidance)) **(community)**.
- **On it by default**: Jita (same dev blog) and Zarzakh (Havoc notes) **(CCP)**. That both still are for a new character in 2026 rests on [a forum answer](https://forums.eveonline.com/t/is-there-anything-in-the-game-ui-to-alert-players-that-zarzakh-has-a-lock/515054) **(community)**.
- **Other options**: avoiding systems with recent pod kills (support page above), and EDENCOM and Triglavian Minor Victory systems, separately ([patch notes 18.10](https://www.eveonline.com/news/view/patch-notes-for-version-18-10)) **(CCP)**. Their defaults are **(unknown)**, and so is the preference a new character starts with.

## 5. What other mappers do

All **(code)**.

| | Pathfinder | Wanderer | Tripwire |
|---|---|---|---|
| Read at | [goryn-clade fork, `e892ac9`](https://github.com/goryn-clade/pathfinder/blob/e892ac9b129220eaeda22d57137f5c819b2355a4/app/Controller/Api/Rest/Route.php) | [`d8bf458`](https://github.com/wanderer-industries/wanderer/blob/d8bf45864c8e693d912523671e85e2de695e8f32/lib/wanderer_app/map/map_routes.ex) and [eve-route-builder `ed3de53`](https://github.com/wanderer-industries/eve-route-builder/blob/ed3de53cb3c589e166bdf5fc6ae1f7ae0452b24f/src/utils/dijkstra.ts) | [`a9c4917`](https://bitbucket.org/daimian/tripwire/src/a9c49177eb4f695497d26103bc632a496ee08b2d/app/js/guidance.js) |
| Who works out the route | ESI's old `GET`, with its own fewest-jumps search as fallback | Its own service, a copy of the old ESI code | Its own search in the browser |
| Choices offered | Shortest or secure | Shortest or secure | Shortest, prefer high, avoid null, avoid high |
| Cost of an unwanted system | 50,000 against 1 (ESI) | 50,000 against 1 | 101 against 1 |
| Low against null | Same | Same | Same, except in "avoid null" |
| Wormhole jump | Same as a gate jump into that system | Same | Not mixed in: gate route to the nearest system in the chain |
| J-space under secure | Costs 50,000 (ESI); free in the fallback | Costs 50,000 | – |
| Zarzakh | Not handled | Always avoided | +100, "Always avoid Zarzakh for its 6h wait" |

- **None gives wormhole jumps a weight of their own.** They filter instead. Pathfinder can leave out reduced, critical and end-of-life holes. Wanderer can leave out critical, end-of-life and frigate-size holes, or all wormholes; by default it leaves out end-of-life ones only.
- **Pathfinder is of two minds about J-space.** Its own filter for secure routes drops low-sec and null-sec systems but keeps J-codes, with the comment "WHs are supposed to be 'secure'" (`filterJumpData`). It then asks ESI, which charges 50,000 for them all the same. The original [exodus4d repo](https://github.com/exodus4d/pathfinder/tree/62dc991760e3d0bfde078affde20a3fcc6ed2360) has had no commit on its main branch since April 2020.
- **Wanderer** can also avoid Pochven, EDENCOM and Triglavian systems, all off by default, and takes a list of systems to avoid.
- **Tripwire** still treats Samanuni – Athounon as closed unless the Caldari hold Athounon (`fw.js`), which patch 21.06 ended. It has a player-made avoid list too, off by default, which starts with Tama and Rancer.

## 6. Choices this leaves open

For [#600](https://github.com/arrglarks/polarized/issues/600). Facts beside each, no recommendation.

1. **CCP's weights or simpler ones.** CCP's set null-sec apart from low-sec; the mappers' 50,000 against 1 doesn't.
2. **The penalty.** Fixed at 50, or a setting. At 50 and above it acts as a strict order.
3. **J-space under Safer.** With CCP's weights it counts as null-sec, so Safer all but ignores the map's chain whenever a high-sec route exists, however long. Pathfinder's comment shows the opposite view.
4. **J-space under Less secure.** With CCP's weights it is worse than high-sec, per system.
5. **Zarzakh.** Never pass through, as the client and Wanderer do, or at a cost, as Tripwire does. Also whether it can be a start or a destination. From inside, the usable gate depends on the pilot's lock, which ESI's spec doesn't mention.
6. **Jita and other avoidance.** The client's default list has Jita. Whether Polarized has any avoidance list.
7. **Pochven Home systems.** Whether to say that their gates need standing.
8. **Ties.** Equal cost can mean different lengths (§1), so a rule such as fewest jumps keeps the count stable.
9. **Which connections count**: end of life, critical mass, size. The mappers leave this to the user.

## 7. Not verified

- The client itself. That it uses the published formula rests on CCP's guide; that ESI does was tested.
- Whether the client plots a route to Zarzakh, and how it breaks ties.
- The default avoidance list, the default preference and the other avoid options on a new character today.
- Support pages could only be read through the help centre's own API, not as web pages (403).
