# Layout methods that keep crossings low and cards still

Research for [#642](https://github.com/arrglarks/polarized/issues/642), part of [#641](https://github.com/arrglarks/polarized/issues/641). Checked on 28 December 2026.

This gives facts, trade-offs and a shortlist. It doesn't choose the layout.

How to read the claims: **[ran]** means measured here on synthetic graphs. Everything else is what the linked source says. [Not verified](#not-verified) lists what is still open.

## Shortlist for the prototype

| Slot | Try first | Why | Fallback |
|-|-|-|-|
| Stepped, every connection counts | **ELK layered** (`elkjs`), with its *model order* set to the cards' last top-to-bottom order | After ten edits, less than half the tree's crossings at 40 and 100 systems, and slightly fewer at 15. It moves far fewer cards than ELK run fresh **[ran]** | dagre, run from several input orders and keeping the best. Much smaller, but it moves nearly every card |
| Free-form | **ELK stress** (`elkjs`), `interactive` from the last positions, then ELK's overlap removal | Among the fewest crossings up to 40 systems, and few cards move far **[ran]** | WebCola from the last positions. Tiny, never overlaps cards, can pin homes, but no npm release since 2019 |
| Only finds room for what is new | **Our own placement code**: nothing already placed moves, and each new system takes the free spot with the fewest faults | No library does just this. A sketch of about 25 lines took under 1 ms per edit **[ran]** | The same, with a small allowance to move a few cards when a loop closes |

Three things the prototype should settle, because the measurements leave them open:

1. Whether the stepped layout is steady enough. The first choice still moves 23–37% of cards by more than a card's width per edit. Steadier stepped variants cross more.
2. Whether free-form copes with a big hub. At 100 systems with a hub of 25 it draws dozens of lines behind cards.
3. Whether "only find room for what is new" needs an allowance to move cards. Without one its crossings roughly double, or more, within ten edits.

## Main findings

1. **Counting every connection in dagre gives more crossings than today's tree, not fewer** **[ran]**. dagre's ordering is the weak part: ELK and Graphviz dot get far fewer on the same graphs.
2. **Maps like ours can almost always be drawn with no crossings at all.** With up to 3 loops it is certain; with 8 loops 69–96% of random test maps allow it **[ran]**. The hard part is doing it with wide cards while keeping cards still.
3. **Full stability and the same picture for everyone can't both be had** if positions depend only on which systems and connections are shown. They nearly can if the order things were *first seen* may count too, but that costs crossings.
4. **Lines behind cards are mostly a line-drawing problem in stepped layouts.** ELK and dagre keep a lane free for each long line. Drawing the line through that lane gave none behind a card in 180 test maps **[ran]**. Our plain curves ignore the lane.
5. **A dagre patch release moves today's tree.** 3.1.5 places cards differently from the 3.1.4 we lock **[ran]**. See [below](#dagre-315-moves-todays-tree).

## Libraries

Sizes are for the parts we would import, bundled and minified with esbuild **[ran]**. For scale, the app's whole JavaScript bundle is 526 KB (172 KB gzipped) in a local build. Versions, dates and licenses come from the npm registry.

| Library | Version, date | License | Minified / gzipped | Takes earlier positions or order | Same result everywhere |
|-|-|-|-|-|-|
| [`@dagrejs/dagre`](https://registry.npmjs.org/@dagrejs/dagre) (in the app) | 3.1.5, 2026-12-11 | MIT | 50 / 17 KB | Partly, see below | Yes **[ran]** |
| [`elkjs`](https://registry.npmjs.org/elkjs) | 0.12.2, 2026-11-25 | EPL-2.0 or GPL-3.0+ | 1,496 / 451 KB | Yes, several ways | Yes **[ran]** |
| [`webcola`](https://registry.npmjs.org/webcola) | 3.4.0, **2019-05-10** | MIT | 60 / 18 KB | Yes, and can pin cards | Yes **[ran]** |
| [`d3-force`](https://registry.npmjs.org/d3-force) | 3.0.1, 2026-11-03 | ISC | 14 / 6 KB | Yes, and can pin cards | Only with explicit starting positions **[ran]** |
| [`@hpcc-js/wasm-graphviz`](https://registry.npmjs.org/@hpcc-js/wasm-graphviz) | 1.32.1, 2026-12-08 | Apache-2.0, around Graphviz (EPL-2.0) | 831 / 644 KB | `neato` and `fdp` only, not `dot` | Not tested; WebAssembly |
| [`@viz-js/viz`](https://registry.npmjs.org/@viz-js/viz) | 3.32.0, 2026-12-09 | MIT, around Graphviz (EPL-2.0) | 1,545 / 490 KB | As above | Not tested; WebAssembly |
| [`cytoscape`](https://registry.npmjs.org/cytoscape) + [`cytoscape-fcose`](https://registry.npmjs.org/cytoscape-fcose) | 2.2.0, **2023-01-17** | MIT | 578 / 178 KB | Yes, and can pin cards | No, see below |
| [`ngraph.forcelayout`](https://registry.npmjs.org/ngraph.forcelayout) | 4.0.0, 2026-11-22 | MIT | 139 / 46 KB | Yes, and can pin cards | Not tested |
| [`@msagl/core`](https://registry.npmjs.org/@msagl/core) | 1.1.28, 2026-12-19 | MIT | 751 / 189 KB | No setting found | Not tested; its random numbers are seeded |
| [`d3-dag`](https://registry.npmjs.org/d3-dag) | 2.0.0, 2026-11-23 | MIT | 142 / 48 KB | None documented | Not tested |
| [`@khalidsaidi/topoloom`](https://registry.npmjs.org/@khalidsaidi/topoloom) | 0.4.0, 2026-10-05 | MIT | 95 / 36 KB | None documented | Says it is deterministic |
| [`arqlet`](https://registry.npmjs.org/arqlet) | 0.21.0, 2026-12-24 | MIT or Apache-2.0 | Not measured | Yes, that is its purpose | Not tested; WebAssembly |

All of them work offline: they compute locally and can be bundled.

### Our content security policy rules some out

The app sets [`default-src 'self'`](../../crates/app/tauri.conf.json) and no `script-src`, so scripts fall back to that.

- **WebAssembly is blocked** unless `script-src` gains `'wasm-unsafe-eval'` ([MDN](https://developer.mozilla.org/en-US/docs/Web/HTTP/Reference/Headers/Content-Security-Policy/script-src)). That affects both Graphviz builds, `libavoid-js` and `arqlet`.
- **`ngraph.forcelayout` builds its code with `new Function`**, which the policy also blocks. Its ready-made 2D bundle still contains `new Function` calls.
- `elkjs`, dagre, WebCola and d3-force need neither (checked in the bundled code).

### Licenses

The app is MIT.

- **MIT, ISC and Apache-2.0** need their notices kept, nothing more in practice.
- **EPL-2.0** (ELK, Graphviz): we may ship it in an MIT app. We must say that ELK's source is available under the EPL and how to get it, and any change to ELK's own files stays EPL ([license, sections 1 and 3](https://github.com/kieler/elkjs/blob/ac0e4e26958683be9b4cfd99a7c3f8f7c7a29300/LICENSE.md)). An entry in `THIRD_PARTY_NOTICES` is the natural place. This is a reading of the license, not legal advice.
- **LGPL-2.1** ([`libavoid-js`](https://registry.npmjs.org/libavoid-js), a line router): usable, but users must be able to swap the library, which is awkward for bundled code.
- **GPL-2.0 or 3.0** ([OGDF](https://github.com/ogdf/ogdf/blob/a3b33e749611651ec30127b5ae08c4bd84af8995/LICENSE.txt), the main planar-drawing library): it would put the whole shipped app under the GPL.

### Notes per library

**dagre.** Version 3.1 added "dynamic layout" ([PR #512](https://github.com/dagrejs/dagre/pull/512)), on by default. It is weaker than it sounds:

- The memory belongs to one `Graph` object, which must be kept and edited ([`layout.ts`](https://github.com/dagrejs/dagre/blob/0408ab879c8a0cfb105889fdc1c70a52027f9910/lib/layout.ts)). `layout.ts` in the app builds a new graph each time, so it has no effect today.
- When ordering, it compares only the bends of long lines, not cards ([`compareByOldOrder`](https://github.com/dagrejs/dagre/blob/0408ab879c8a0cfb105889fdc1c70a52027f9910/lib/util.ts#L361)). In the tests it barely changed how much moved **[ran]**.
- It also accepts left-right `constraints` and a `customOrder` function, so our own ordering could replace dagre's ([types](https://github.com/dagrejs/dagre/blob/0408ab879c8a0cfb105889fdc1c70a52027f9910/lib/types.ts)).
- It reserves room for a line's label if the line is given a width and height (`makeSpaceForEdgeLabels` in `layout.ts`).

**ELK.** It holds several methods; elkjs 0.12.2 lists `layered`, `stress`, `force`, `mrtree`, `radial` and overlap removal, among others **[ran]**. Ways to pass in the past:

- **Model order** keeps the order of the input list unless that costs a crossing ([option source](https://github.com/eclipse-elk/elk/blob/b00ee8ada86fbb0ee19b107a4f26c81886d9da44/plugins/org.eclipse.elk.alg.layered/src/org/eclipse/elk/alg/layered/Layered.melk)). ELK's authors recommend it for stability, and say that forcing it makes a much steadier drawing with more crossings ([Domrös and von Hanxleden, 2024](https://arxiv.org/abs/2406.11393)).
- **Interactive strategies** and **semi-interactive** read earlier positions (same option source). Its maintainers say these only *somewhat* keep positions and can't fix them exactly ([elk#355](https://github.com/eclipse-elk/elk/issues/355)), and that changing graphs are out of scope for ELK layered ([elkjs#100](https://github.com/kieler/elkjs/issues/100)).
- **Stress** can start from earlier positions and has a `fixed` option per node ([option source](https://github.com/eclipse-elk/elk/blob/b00ee8ada86fbb0ee19b107a4f26c81886d9da44/plugins/org.eclipse.elk.alg.force/src/org/eclipse/elk/alg/force/stress/Stress.melk)).

Cost: it would nearly quadruple the app's JavaScript. It can run in a web worker ([README](https://github.com/kieler/elkjs/blob/ac0e4e26958683be9b4cfd99a7c3f8f7c7a29300/README.md)), and its layout call is always asynchronous.

**WebCola.** Starts from given positions, holds `fixed` nodes, keeps cards from overlapping and accepts spacing rules, including "always left to right" ([`layout.ts`](https://github.com/tgdwyer/WebCola/blob/39539f2dccb04cb321fa9e2ee9532f9e1a9b456d/src/layout.ts)). A `fixed` node is only heavily weighted, so it can shift slightly. Upkeep is the worry: recent commits touch only the README and dependencies ([history](https://github.com/tgdwyer/WebCola/commits)).

**d3-force.** Treats each card as a circle for overlap ([`collide.js`](https://github.com/d3/d3-force/blob/v3.0.1/src/collide.js)), which wastes room around a 168×64 card. It had by far the most crossings of the free-form methods **[ran]**.

**Graphviz.** `dot` had the fewest crossings of all at 100 systems and moved less than ELK run fresh **[ran]**, but it takes no earlier positions: [`pos`](https://graphviz.org/docs/attrs/pos/) and [`pin`](https://graphviz.org/docs/attrs/pin/) work only in `neato` and `fdp`.

**fcose.** Its fixed, aligned and relative placement rules suit us ([README](https://github.com/iVis-at-Bilkent/cytoscape.js-fcose#readme)), but it calls `Math.random()` directly ([`spectral.js`](https://github.com/iVis-at-Bilkent/cytoscape.js-fcose/blob/master/src/fcose/spectral.js)), needs Cytoscape, and has had no release since January 2023.

**Two newcomers to watch, not to build on yet.** `topoloom` is the only maintained MIT planar-drawing package found on npm (3 GitHub stars, see [Planar methods](#planar-and-near-planar-methods)). `arqlet` is an incremental layout engine that is seven weeks old and calls itself a prototype with a provisional API ([README](https://github.com/intentweave/arqlet#readme)).

### Same result on every machine

JavaScript guarantees exact results for `+ - * /` and `Math.sqrt`. It allows each engine its own rounding for `Math.sin`, `cos`, `exp`, `log` and `pow` ([ECMAScript](https://tc39.es/ecma262/multipage/numbers-and-dates.html#sec-function-properties-of-the-math-object)). This matters because Tauri uses Chromium on Windows and WebKit on macOS and Linux ([Tauri](https://v2.tauri.app/reference/webview-versions/)).

**[ran]** The same layouts in V8 14.6 (Chromium's engine) and JavaScriptCore (WebKit's), both on one Apple-silicon Mac:

- `Math.sin`, `cos`, `exp`, `log` and `atan2` did differ in the last digits.
- Today's tree, dagre, ELK layered, ELK stress, ELK force, WebCola and our placement sketch were **identical to the last digit**, fresh and from earlier positions.
- d3-force differed by up to 0.00000001 px, because it places its starting points with `sin` and `cos`. Given explicit starting positions it was identical.
- Input order made no difference once systems and connections were sorted by ID, as the app already does.

So any of the shortlisted methods can give every member the same picture, as long as they get the same input. If that input includes earlier positions, members' pictures differ.

## Measurements

**[ran]** The numbers compare methods with each other. They don't predict real maps.

- **Graphs:** random trees with one hub (a quarter of all systems, at least 6 connections), plus 1, 2, 4 or 8 extra connections that close loops. One home. Four random maps per combination.
- **Edits:** ten per map: 55% add a system, 15% close a loop, 30% remove a connection and whatever the home no longer reaches.
- **Lines:** stepped methods use the app's curve, free-form ones a straight line between card centres. Two lines that share a card never count as crossing.
- **Moved** is relative to the home, among cards present before and after the edit.
- Each cell reads **15 / 40 / 100 systems**.

| Method | Crossings at first | After ten edits | Lines behind other cards, after | Cards moved more than a card's width, per edit |
|-|-|-|-|-|
| Today's tree (dagre 3.1.4) | 1.6 / 4.5 / 9.4 | 1.7 / 3.8 / 10.6 | 2.8 / 5.8 / 10.0 | 3 / 4 / 3% |
| **Stepped** | | | | |
| dagre, every connection | 3.1 / 7.1 / 14.3 | 2.8 / 8.1 / 17.0 | 1.5 / 2.8 / 5.3 | 13 / 9 / 8% |
| dagre, best of 24 input orders | 1.1 / 2.3 / 5.1 | 1.2 / 3.2 / 7.9 | 1.4 / 2.5 / 5.4 | 39 / 61 / 86% |
| ELK layered, fresh each time | 1.1 / 1.5 / 3.1 | 1.3 / 3.5 / 4.8 | 1.6 / 1.8 / 4.1 | 46 / 76 / 88% |
| **ELK layered, model order = last picture** | 1.3 / 1.6 / 5.3 | 1.2 / 1.8 / 3.2 | not measured | 23 / 28 / 37% |
| ELK layered, model order = first seen | 1.4 / 2.3 / 4.4 | 1.6 / 2.6 / 4.3 | not measured | 43 / 63 / 84% |
| ELK layered, semi-interactive | 1.1 / 1.5 / 3.1 | 4.1 / 5.5 / 12.8 | 1.8 / 2.1 / 4.9 | 21 / 16 / 17% |
| Graphviz dot, fresh each time | 1.4 / 1.3 / 1.8 | 0.9 / 1.9 / 2.6 | 1.5 / 2.0 / 4.1 | 12 / 20 / 27% |
| **Free-form** | | | | |
| ELK stress, fresh each time | 0.9 / 1.5 / 7.8 | 1.6 / 1.4 / 7.2 | 1.1 / 3.9 / 37.2 | 80 / 86 / 84% |
| **ELK stress, from last positions** | 0.9 / 1.5 / 7.8 | 1.1 / 1.1 / 5.3 | 0.5 / 3.4 / 35.9 | 7 / 5 / 3% |
| WebCola, from last positions | 1.4 / 2.4 / 6.7 | 1.8 / 4.3 / 7.9 | 0.9 / 3.8 / 22.1 | 4 / 5 / 4% |
| d3-force, from last positions | 4.9 / 12.4 / 25.6 | 3.6 / 7.4 / 13.3 | 0.9 / 3.4 / 20.9 | 4 / 8 / 14% |
| **Only what is new** | | | | |
| **Our sketch, from last positions** | 0.6 / 2.2 / 6.7 | 2.6 / 4.4 / 15.3 | 1.9 / 4.1 / 22.9 | 0 / 0 / 0% |
| Our sketch, replayed in first-seen order | 4.6 / 9.8 / 23.2 | 2.6 / 8.5 / 31.5 | 3.8 / 7.7 / 34.9 | 5 / 6 / 5% |
| WebCola, old cards locked | 1.4 / 2.4 / 6.7 | 3.3 / 5.3 / 12.3 | 2.9 / 5.3 / 24.1 | 0 / 0 / 0% |

What stands out:

- **The tree is already steady.** Any new layout will be compared with 3–4% of cards moving far per edit.
- **Free-form methods from the last positions nudge everything.** Few cards move far, but 99–100% move by more than a pixel at every edit. Only the "only what is new" methods leave cards exactly where they are.
- **ELK stress lets cards overlap**: about 1 pair at 40 systems, 22 at 100. A second pass with ELK's `sporeOverlap` removed all of them. Crossings stayed about the same, but at 100 systems 28% of cards then moved far (12% with lines 350 px long instead of 250).
- **A big hub hurts free-form most.** All the hub's cards want to be the same distance from it, and wide cards don't fit in that ring. Folded dead ends would ease this; the tests had none.
- **Speed is fine for what is on the shortlist.** Typical time per edit at 100 systems: ELK layered 25 ms, ELK stress from last positions 29 ms, WebCola 138 ms, our sketch 0.3 ms. ELK stress run fresh took 1.2 s. Three runs shared the machine, so treat these as upper bounds.

### Lines and labels

A layered method gives each long line a lane between cards. In 180 maps (15, 40 and 100 systems, 0 to 8 loops) **[ran]**:

- ELK's own line routes passed behind **no** unrelated card.
- dagre's did not either, once each line was kept level across the columns it passes. Joining dagre's points with plain straight pieces did clip cards.

So a stepped layout needs a line component that follows given points. Free-form methods give no lanes and need either extra room or a separate line router, such as `@msagl/core`'s spline router (MIT) or libavoid (LGPL).

## Keeping a changing map recognisable

**What the research says works**

- **Keep existing things where they are.** The definition commonly used: existing nodes and lines should move as little as possible when the graph changes ([Archambault and Purchase, 2016](https://cronfa.swansea.ac.uk/Record/cronfa20860/Download/0020860-28042015144237.pdf), quoting Coleman and Parker).
- **It helps with some tasks, not all.** Stability helped people find a particular spot again and follow long paths. It helped little when the thing they needed was highlighted all along (same paper, section 3.4). An earlier study found little effect on speed or errors ([2011](https://pubmed.ncbi.nlm.nih.gov/20498503/)). Finding a system again and tracing a route are what our map is for, so stability should matter here.
- **Animate moves.** Animated transitions help compared with none, and help most when a drawing isn't stable (2016 paper, sections 3.4 and abstract).
- **Fewer crossings matter most among drawing styles.** Of five qualities tested, cutting crossings had by far the largest effect on understanding ([Purchase, 1997](https://doi.org/10.1007/3-540-63938-1_67)).
- **Stability and crossings pull against each other.** ELK's authors say so for layered drawings ([2024](https://arxiv.org/abs/2406.11393)), and the table above shows it.

**How stability is measured**

[Misue, Eades, Lai and Sugiyama (1995)](https://doi.org/10.1006/jvlc.1995.1010) started this field. Two of their ideas are used most: *orthogonal order* (what was above or left of something stays so) and *proximity* (neighbours stay neighbours), as summed up in the [2024 ELK paper](https://arxiv.org/abs/2406.11393).

[Bridgeman and Tamassia (2002)](https://www.jgaa.info/index.php/jgaa/article/download/paper53/2910) tested many measures against people's judgement:

- **Best:** relative position (orthogonal order, ranking) and whether a card's nearest neighbours stay the same.
- **Good:** average distance moved.
- **Poor:** the largest single move alone, and cluster-based measures.
- People also relied on the outline of the whole drawing and on large or distinctive items.

For our tests that suggests three numbers per edit: the share of card pairs that swap above/below or left/right, the average distance moved relative to the nearest home, and the share of cards that don't move at all.

## Planar and near-planar methods

**Whether a crossing-free drawing exists.** The only thing that stops a graph being drawn flat is containing one of two patterns, K5 or K3,3 ([Boyer and Myrvold, 2004](https://doi.org/10.7155/jgaa.00091), who also find a flat drawing or the pattern in linear time). K3,3 has 4 independent loops and K5 has 6. So **a chain with up to 3 loops can always be drawn without crossings**. Extra connections between the same two systems never add one.

**[ran]** Share of random maps that can be drawn flat, 2,000 each:

| Systems | 1–3 loops | 4 | 5 | 6 | 8 | 12 |
|-|-|-|-|-|-|-|
| 15 | 100% | 99.7% | 97.5% | 92.5% | 68.8% | 12.8% |
| 40 | 100% | 99.7% | 98.8% | 95.2% | 80.3% | 29.0% |
| 100 | 100% | 100% | 99.8% | 99.2% | 95.7% | 75.8% |

This is useful by itself: a planarity check could tell a test, or the layout, whether a crossing was avoidable. When a graph isn't flat, finding the fewest possible crossings is NP-complete ([Garey and Johnson, 1983](https://doi.org/10.1137/0604033)), so everyone uses rules of thumb.

**Whether it is practical with our cards.**

- Straight lines are always possible on a small grid ([Schnyder, 1990](https://api.openalex.org/works/W1981505946)), but for points, not 168×64 cards. Methods for large nodes exist on paper ([Barequet, Goodrich and Riley, 2004](https://doi.org/10.7155/jgaa.00078)).
- `topoloom` was the one permissive package to try. **[ran]** It rarely suited us as it is: in 19–24 of 24 maps per size and mode it put two systems on the same spot, its right-angled routes lay on top of each other (its README lists this as a known limit), and one edit moved about 80–100% of the cards.
- OGDF does this properly but is GPL and C++.
- Whichever flat arrangement is chosen can change completely after one new connection, so a planar method needs its own answer to stability.

**A middle way.** Start from a good drawing and only allow moves that add no crossing. [ImPrEd (2011)](https://doi.org/10.1111/j.1467-8659.2011.01956.x) is such a method: it improves a layout while keeping its crossings as they are and nodes off lines. No JavaScript version was found, so we would write it. It would fit as a "tidy" step after our own placement.

## Stable and the same for everyone

**Both in full is impossible** if positions depend only on which systems and connections are shown. This argument is ours, not from a source:

> Suppose adding something never moves a card, and the picture depends only on what is shown. Take a home with one system A next to it: A has some spot. In any map that grows from that, A keeps that spot. The same holds for every other system that could be next to the home, and they could all be there together. So every system in EVE would need its own reserved spot around every home.

So something has to give. The options:

| Option | Same for everyone | Steady | Cost |
|-|-|-|-|
| Work it out afresh from what is shown | Yes | No, unless the method is naturally calm like today's tree | Low-crossing methods move most cards |
| Start from each member's last picture | No | Yes | Changes what #17 decided. New members, restarts and missed edits all give other pictures |
| Replay in first-seen order | Yes, once members have the same data | Mostly: 79–83% of edits moved nothing **[ran]** | More crossings than the tree in these tests |
| Model order = first seen (ELK) | Yes, once members have the same data | Little better than fresh | Few crossings, many moves |

**Replaying in first-seen order** needs nothing new stored. Each connection already carries `first_seen`, which is in the shared map. Everyone rebuilds the map connection by connection in that order, and a new one goes last, so nothing else moves. Cards move only when:

- something is removed, as later cards may have been placed around it;
- a member changes a first-seen time, which they may do, or an older sighting arrives late;
- two members see different things, for example by unfolding a hub.

Its weakness is that early systems are placed without knowing which loops will close later. The prototype could try it with a small allowance for moves.

## dagre 3.1.5 moves today's tree

[#641](https://github.com/arrglarks/polarized/issues/641) says the tree stays "with its card positions unchanged". **[ran]** The app's own `layout.ts` gives different positions with dagre 3.1.5 than with 3.1.4:

| | 15 systems | 40 systems | 100 systems |
|-|-|-|-|
| Maps that differ (of 50, without loops) | 24 | 50 | 50 |
| Cards moved | 18% | 58% | 81% |
| Furthest move | 429 px | 936 px | 2,379 px |

The likely cause is a changed tie-break between siblings ([dagre PR #533](https://github.com/dagrejs/dagre/pull/533)). `package.json` allows it (`^3.1.4`); only the lockfile holds 3.1.4. Members on app versions with different dagre versions would also see different trees. Pinning the exact version, plus a test with saved positions, would guard the promise.

## Not verified

- **Nothing ran inside the app or a Tauri window.** The content security policy effects come from its rules and the bundled code.
- **Windows, Linux and Intel** were not tested for identical results. Exact arithmetic should give them, but only one Mac was used.
- **Several homes, joined chains, separate chains, unknown systems, folded hubs, parallel connections and labels** were not in the test graphs. In particular, "homes never move" was tested for one home only.
- **Real map shapes.** The random graphs may have harder or easier loops than real ones.
- **Spacing and settings** were plausible, not tuned. The placement sketch is a rough first version.
- **Not every paper was read in full.** Abstract only: Archambault, Purchase and Pinaud 2011, Boyer and Myrvold 2004, Garey and Johnson 1983, Barequet et al. 2004, Schnyder 1990 and ImPrEd 2011. Misue et al. 1995 was read only through the 2024 ELK paper, and Purchase 1997 only as a search extract, because the publishers' pages failed or refused.
- **Purchase and Samra (2008)**, who report that very high or very low stability beat a middle setting, was seen only as a [search extract](https://research.monash.edu/en/publications/extremes-are-better-investigating-mental-map-preservation-in-dyna/). If it holds, a half-stable layout may be the worst choice.
