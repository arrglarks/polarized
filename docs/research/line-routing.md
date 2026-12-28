# Routing lines around cards

Research for [#643](https://github.com/arrglarks/polarized/issues/643), part of the map [#641](https://github.com/arrglarks/polarized/issues/641). Card positions are taken as given; where cards go is [#642](https://github.com/arrglarks/polarized/issues/642). This lists options and trade-offs. It doesn't choose one.

Checked on 2026-12-28. **[ran]** marks what I measured myself; everything else is what the linked source says. How I measured is [at the end](#how-this-was-measured).

## Shortlist

| # | Worth prototyping | For | Against |
| --- | --- | --- | --- |
| 1 | **Our own: today's curve if it is clear, else the best clear curve** from a fixed list of sides and bends | Looks like today; the most stable; no library | Finds no clear curve for some lines when gaps are small; does little about crossings |
| 2 | **Our own: shortest path around card corners**, corners rounded. Alone, or as the fallback for 1 | Never went behind a card in any test; no library | Lines bunch up at the same corners, so it needs a step that spreads them out |
| 3 | **MSAGL, right-angled mode** (`@msagl/core`, MIT) | Spreads lines out itself; plain JavaScript, so no change to the app's security policy | Many lines jump on a small change; adds about 145 KB gzipped |
| 4 | **libavoid, right-angled mode with a crossing penalty** (WebAssembly, LGPL) | By far the fewest crossings; spreads lines out itself | LGPL duties; the security policy must allow WebAssembly; the established build is slow with the penalty, the fast one is weeks old |

1 with 2 as its fallback is one candidate, and the cheapest to try. 3 and 4 answer a different question: whether right-angled lines suit this map at all. All four give the same routes on every machine, if [two rules](#same-result-on-every-machine) are kept.

## Facts that matter for the prototype

- **Every line can be kept clear of cards** as long as there are gaps between them. Methods 2, 3 and 4 managed it on all 50 random maps, except libavoid on the tightest one (0.4 lines per map). **[ran]**
- **The tree's gaps are tight.** Siblings are 14 px apart left to right (`NODE_SEP` in `layout.ts`). A line fits through with at most 7 px on each side; two lines 20 px apart don't, and neither does a label (`LABEL_BOX` is 16 px high).
- **WebAssembly is blocked today.** The app's policy is `default-src 'self'` with no `script-src` (`tauri.conf.json`). It would need `script-src 'self' 'wasm-unsafe-eval'`, as [Tauri's docs](https://v2.tauri.app/security/csp/) also say. Every WebAssembly library failed under today's policy in WebKit and Chromium. **[ran]**
- **Lines can leave from any side with no change to Svelte Flow's setup**: the line component draws whatever path it is given.
- **Two lines between the same systems need about 20 px between them**, because each has a 20 px wide click area.

## Libraries

Sizes are minified JavaScript built with esbuild, then gzipped **[ran]**. Versions and dates are from the npm registry (each name links to its entry).

| Library | License | Version, date | Size (gzip) | Verdict |
| --- | --- | --- | --- | --- |
| [`libavoid-js`](https://registry.npmjs.org/libavoid-js) | LGPL-2.1-or-later | 0.5.0, 2026-11-26 | 61 KB + 476 KB wasm (23 + 177) | Shortlist, but wait for the next release |
| [`libavoid-rust`](https://registry.npmjs.org/libavoid-rust) | LGPL-2.1-or-later | 0.3.0, 2026-11-15 | 81 KB + 862 KB wasm (19 + 308) | Fastest; very new |
| [`obstacle-router`](https://registry.npmjs.org/obstacle-router) | LGPL-2.1 | 0.1.2, 2026-04-18 | 185 KB (48) | No: a TypeScript port of libavoid, no WebAssembly, but slower, and polyline mode crashed **[ran]** |
| [`@msagl/core`](https://registry.npmjs.org/@msagl/core) | MIT | 1.1.28, 2026-12-19 | 590 KB (146) | Shortlist |
| [`elkjs`](https://registry.npmjs.org/elkjs) | EPL-2.0 or GPL-3.0-or-later | 0.12.2, 2026-11-25 | 1.5 MB (451) | No: can't route between fixed cards |
| [`@hpcc-js/wasm-graphviz`](https://registry.npmjs.org/@hpcc-js/wasm-graphviz) | Apache-2.0, bundles Graphviz (EPL-2.0) | 1.32.1, 2026-12-08 | 831 KB (644) | Not tested on maps: [keeps given positions](https://graphviz.org/doc/info/command.html) (`neato -n`), but large and WebAssembly |
| [`webcola`](https://registry.npmjs.org/webcola) | MIT | 3.4.0, 2019-05-10 | 79 KB (23) | No: no release since 2019 |

For scale, the app's own JavaScript bundle is about 526 KB before gzip **[ran]**. All of these work offline once bundled.

### libavoid

The reference for this problem: "object-avoiding polyline and orthogonal connector routing for use in interactive diagram editors" ([Adaptagrams README](https://github.com/mjwybrow/adaptagrams/blob/master/README.md)). Orthogonal means right-angled. Its [settings](https://github.com/mjwybrow/adaptagrams/blob/master/cola/libavoid/router.h) cover the distance to cards, the distance between lines and a cost per bend. Two limits:

- Only right-angled lines are spread apart ("nudged"). In polyline mode, parallel connections got the same path. **[ran]**
- The crossing penalty is documented as "still experimental" and "not recommended for normal use". It still made the largest difference to crossings of anything tested. **[ran]**

The builds differ more than their shared name suggests:

- **`libavoid-js` 0.5.0 needs `'unsafe-eval'`**, which is a much wider permission than `'wasm-unsafe-eval'`. The [fix](https://github.com/Aksem/libavoid-js/pull/45) was merged a day after the release. The build in the repo's `master` has no such code **[ran]**, but isn't on npm.
- **0.5.0 is also slow in some cases.** The [changelog](https://github.com/Aksem/libavoid-js/blob/master/CHANGELOG.md) lists a 10–20× speed-up as unreleased. With fixed sides on a 100-card tree it took 9 s; the `master` build took 0.8 s, `libavoid-rust` 0.03 s. **[ran]**
- **0.4.5 and older aren't repeatable.** The same call twice in a row gave different routes **[ran]**. The original library has an [open issue](https://github.com/mjwybrow/adaptagrams/issues/27) about it. The fork that `libavoid-js` uses made routing deterministic in its [1.0.7](https://github.com/Aksem/adaptagrams/blob/master/CHANGELOG.md).
- **`libavoid-rust`** is a port [checked against the C++ output](https://github.com/cayduck/libavoid-rust/blob/main/PORTING.md). Its repo dates from 2026-11-13, its last push was two days later, and it had no stars or issues. It needs only `'wasm-unsafe-eval'`. **[ran]**
- `@cp949/libavoid-js` 0.6.1 is a one-person fork of `libavoid-js` with the eval fix released. **[ran]**

Ready-made wrappers don't fit. [`avoid-nodes-edge-svelte`](https://registry.npmjs.org/avoid-nodes-edge-svelte) is for Svelte Flow, but its README uses the old Svelte 4 API and pins `libavoid-js` 0.4.5, and its ["MIT" license](https://github.com/awaisshah228/react-flow-avoid-nodes-routing/blob/turbo-package/LICENSE) adds a ban on republishing. The JointJS and React Flow ones are tied to those frameworks.

### What the LGPL would ask

Not legal advice. libavoid's [LGPL 2.1](https://github.com/Aksem/libavoid-js/blob/master/LICENSE), section 6, lets an app under any license include the library if that license permits changing the app for one's own use and reverse engineering to debug such changes; MIT does. Each release would have to:

1. say prominently that it uses libavoid and that the LGPL covers it, and list its copyright wherever the app shows copyright notices, such as the About dialog;
2. include the LGPL's text (`THIRD_PARTY_NOTICES` already does this job for other sources);
3. offer the library's source from the same place as the download, with what is needed to rebuild the app with a changed library.

Tauri [embeds the frontend's files](https://v2.tauri.app/concept/architecture/) in the binary, so users can't swap the `.wasm` file. Point 3 then rests on the app's own public source and build steps. Our code stays MIT. Copying libavoid code into our files would not. Adaptagrams also [sells other licenses](https://github.com/mjwybrow/adaptagrams/blob/master/README.md), but the ports have further authors.

`elkjs` and Graphviz ([EPL 2.0](https://www.eclipse.org/legal/epl-2.0/), section 3) ask for less: say where their source is and keep their notices.

### MSAGL

Microsoft's layout library in TypeScript, [MIT](https://github.com/microsoft/msagljs/blob/main/LICENSE), last changed this month. `routeEdges` and `routeRectilinearEdges` accept cards already in place. **[ran]**

- **Right-angled mode** kept lines apart (21 px or more between parallel connections) and clear of cards. Its weakness is stability: on the loose map, removing one dead end moved 35% of all lines by more than 25 px on average.
- **Spline mode** looks more natural, but parallel connections end up 2–4 px apart.
- **Sleeve mode** is the fastest, but crashed on the tree map.

### ELK

`elkjs` has no algorithm that only routes lines: its own list has 12, and none is libavoid **[ran]**. ELK's [libavoid option](https://eclipse.dev/elk/reference/algorithms/org-eclipse-elk-alg-libavoid.html) does exactly that, but [runs a separate native program](https://eclipse.dev/elk/blog/posts/2022/22-11-17-libavoid.html). ELK's authors explain that the layered algorithm's router [depends on cards being in layers](https://github.com/eclipse-elk/elk/issues/315). So ELK's lines only come with ELK's layout, which is a point for #642.

## Simple methods of our own

### Pick a clear curve

Draw today's curve. If it passes behind a card, try the 16 pairs of sides with a few bends each, and take the shortest clear one.

- Cost: 80–180 ms for 100 cards, unoptimised, about 60 lines of code. **[ran]**
- On the tree, 104 of 116 lines kept exactly today's path, and no line stayed behind a card. **[ran]**
- It fails when gaps are small, as a single curve can't weave. See the table. It needs a fallback.
- It adds crossings on the tree (83 → 129 on average), as curves swing wide around columns. Charging for crossings with lines already drawn helped by only 3–11%. **[ran]**

### Shortest path around corners

Link the card corners that can see each other, then find the shortest path. Always finds a way if there is a gap.

- Cost: 210–270 ms for 100 cards, unoptimised, about 60 lines. Most of it is the visibility check, which can be kept while cards stand still. **[ran]**
- Lines share corners, so several run on top of each other there. Spreading them apart is the hard part, and is what libavoid and MSAGL bring.
- Raw paths have sharp corners; rounding them must stay within the clearance.

A right-angled version on a grid of card edges is similar. [`@vflow/routing`](https://github.com/vflowjs/vflow) (MIT, for Angular) is a short worked example, including a setting that makes a line prefer its previous route. It doesn't keep lines apart from each other.

### How often each fails

Averages over 10 random maps of 100 cards each. **[ran]**

| Map | Lines | Behind a card today | No clear curve | Corner paths, behind | MSAGL right-angled, behind | libavoid, behind |
| --- | --- | --- | --- | --- | --- | --- |
| Tree, 12 cross-links | 116 | 5.9 | 0 | 0 | 0 | 0 |
| Tree, 30 cross-links | 134 | 14.9 | 0 | 0 | 0 | 0 |
| Loose, gaps about 110 × 70 px | 126 | 55.5 | 2.3 | 0 | 0 | 0 |
| Loose, gaps about 60 × 40 px | 126 | 60.8 | 23.4 | 0 | 0 | 0 |
| Loose, gaps about 55 × 34 px | 126 | 63.2 | 28.3 | 0 | 0 | 0.4 |

| Crossings per map | Today | Clear curve | MSAGL right-angled | libavoid | libavoid + crossing penalty |
| --- | --- | --- | --- | --- | --- |
| Tree, 12 cross-links | 83 | 129 | 125 | 119 | **35** |
| Tree, 30 cross-links | 245 | 381 | 349 | 339 | **135** |
| Loose, 110 × 70 px | 218 | 190 | 151 | 138 | **83** |

Corner paths are left out of the second table: they run on top of each other, so counting crossings would flatter them. The random maps are much more tangled than a real one, so compare the columns rather than reading the numbers as a forecast.

## Which side a line leaves from

Checked in the source of the installed version, `@xyflow/svelte` 2.0.3 (npm has 2.1.0, whose changelog lists nothing about this).

- **Svelte Flow needs handles, but doesn't care about the path.** It drops a line if either card lacks a [matching handle](https://github.com/xyflow/xyflow/blob/%40xyflow/svelte%402.0.3/packages/system/src/utils/edges/positions.ts). Otherwise it passes the handle positions to our component, and [`BaseEdge`](https://github.com/xyflow/xyflow/blob/%40xyflow/svelte%402.0.3/packages/svelte/src/lib/components/edges/BaseEdge.svelte) draws any path it is given.
- **Simplest:** keep the two invisible handles per card, compute routes in `flowGraph`, and put the points in the line's `data`. `SIDES` then stops mattering for routed lines. `labelledAt` already hands over label spots this way.
- **Alternative:** four [handles with IDs](https://svelteflow.dev/learn/customization/handles), picked with `sourceHandle` and `targetHandle`. This only gives side midpoints, so it can't separate parallel connections.
- **Hidden handles** must keep their size (`opacity: 0`, not `display: none`), as they do now.
- **Don't turn on `onlyRenderVisibleElements`** with routed lines. It decides by [the box around the two cards](https://github.com/xyflow/xyflow/blob/%40xyflow/svelte%402.0.3/packages/system/src/utils/edges/general.ts), so a detour outside it would vanish. It is off today.

Free choice of side has a cost: on the tree, libavoid sent many ordinary lines out of card tops and bottoms, which loses the left-to-right reading. Its pins can carry a [cost](https://github.com/Aksem/libavoid-js/blob/master/docs/connectors.md) to prefer some sides. I didn't try that. Our own methods can do the same by only leaving the usual sides when blocked.

## Parallel connections

- **No library is needed.** Give the lines of a pair evenly spaced lanes and shift both ends and the curve by the lane. This would also do for the tree.
- **Spacing: 20 px.** `BaseEdge` adds an invisible click area 20 px wide (`interactionWidth`). Closer lines overlap there, and the one drawn later wins. A card side is 64 px, so it holds three lanes; top and bottom hold eight.
- **libavoid** spread them by its nudging distance (10 px in my runs), only in right-angled mode, and only with `nudgeOrthogonalSegmentsConnectedToShapes` on.
- **Lanes need a fixed order.** Connection IDs never change ([ADR 0010](../adr/0010-connection-id-is-pair-plus-founding-signature.md)), so sort by ID. `layout.ts` sorts connections by pair only, so two between the same systems keep the order they came in. It needs the ID as a tie-break, or two members could see the lanes swapped.
- Switching the founding signature replaces the connection's ID, so its lane may change then.

## Labels

Today's rules in `labelSpot.ts` work on the curve only: `curve()` redraws Svelte Flow's formula. With routed lines, the same walk has to run on the route's points. `clearSpot` already does the right thing in principle: the clear spot nearest the middle. It checks cards and labels, but not other lines.

Placing labels one by one along each route, clear of cards and other labels **[ran]**:

| Lines with no clear spot, 120 × 16 px label | Tree (116) | Loose (126) |
| --- | --- | --- |
| Today's curves | 6 | 19 |
| Clear curve | 2 | 8 |
| Corner paths | 3 | 17 |
| MSAGL right-angled | 15 | 8 |
| libavoid right-angled | 10 | 0 |

- **Label width decides more than the method.** At the 180 px maximum, 46–86 lines of the tree had no clear spot with any method, as its columns are 150 px apart.
- Labels sit on top of other lines often (13–78 lines per map). Preferring spots clear of other lines helps; near a hub there often is none.
- libavoid and MSAGL's routers don't reserve room for labels in the setups tested. MSAGL has a separate label placer, which I didn't test.
- `EdgeLabel` takes any position, and can be clicked wherever it is.

## Stability

Percentage of unrelated lines that moved by more than 25 px, on the tree / loose map **[ran]**:

| Method | Another card moves 10 px | A dead end is removed |
| --- | --- | --- |
| Clear curve | 0 / 0.2 | 0 / 0.9 |
| Corner paths | 0.1 / 0.1 | 0.1 / 0.3 |
| libavoid right-angled | 0.4 / 0.1 | 1.0 / 1.0 |
| MSAGL spline | 1.2 / 0.2 | 2.9 / 0.8 |
| MSAGL right-angled | 0.4 / **8.1** | 0.3 / **35** |

- **Jumps are rare but large.** A line flips to the other side of a card, 100–300 px away, when two ways are almost equally long. Every method does this.
- **Nudging spreads small changes.** With libavoid, up to 5% of lines shift by a pixel or more when one line is removed.
- **Making a line prefer its last route** removed the flips in the 10 px test with corner paths. But the picture then depends on history: after 30 card moves and back, 2–3 lines differed from a fresh start. That is the same trade-off as for the layout: stability against the same picture for every member.
- **Animated moves.** Lines have to follow the cards, so each frame needs new paths. Methods this slow can't be rerun per frame on large maps, so the likely way is to blend the old and new route, resampled to the same number of points. During the blend a line can pass behind a card. Don't count on CSS for this: per [MDN's data](https://github.com/mdn/browser-compat-data/blob/main/css/properties/d.json), Safari parses the `d` property but ignores it. It did work in the newer WebKit test build. **[ran]**

### Same result on every machine

Routes were identical in WebKit and Chromium for corner paths, MSAGL's right-angled mode and libavoid **[ran]**. Two rules keep it so:

1. **No `Math.hypot`, `sin`, `atan2` and the like where a route is chosen.** The [language spec](https://tc39.es/ecma262/multipage/numbers-and-dates.html) allows engines to round these differently. With `Math.hypot`, one line of my clear-curve test took a different way in WebKit than in Chromium, 258 px off. With `Math.sqrt` all were identical. The app runs on both engine families, so this applies to the layout too.
2. **Sort cards and lines by ID first.** With the input reversed, 10–79 lines changed, depending on the method.

## Speed

Median for all routes of a 100-card map, tree / loose, in ms. Node on an M1 Max; WebKit was similar. **[ran]**

| Method | ms |
| --- | --- |
| Clear curve | 83 / 182 |
| Corner paths | 214 / 269 |
| MSAGL right-angled | 30 / 85 |
| MSAGL spline | 108 / 113 |
| libavoid right-angled, `libavoid-js` 0.5.0 | 22 / 126 |
| libavoid right-angled, `libavoid-rust` | 11 / 21 |
| with crossing penalty, `libavoid-js` `master` | 1150 / 3550 |
| with crossing penalty, `libavoid-rust` | 39 / 64 |

Our own two are plain first versions. Routes only change when cards or connections do, not on pan, zoom or the clock tick.

## Not verified

- Nothing was tried inside the app, in the system webviews on macOS, Linux or Windows, or on a real map. WebKit was Playwright's test build (27.2).
- I couldn't open the libavoid papers ([list](https://www.adaptagrams.org/documentation/libavoid.html)), so nothing here rests on them.
- When `libavoid-js` will release its fixes.
- Whether right-angled lines are easier to read on this map. That needs a prototype and the user's eye.
- The license notes are my reading of the texts.

## How this was measured

Synthetic maps only. "Tree" maps ran a random graph through the app's own `layout.ts`, left to right, with 5 parallel connections. "Loose" maps put 168 × 64 px cards on a grid, shifted at random by up to 20 × 15 px, with 120 lines between near neighbours and 6 parallel ones. Unless a table says "averages", it shows one map of each kind.

Clearance was 6 px for libavoid and corner paths, 5 px for MSAGL, 4 px for clear curves. libavoid ran with 10 px nudging, a bend cost of 30, one pin in the middle of each side and, where stated, a crossing penalty of 200. The label test used `libavoid-js` without the penalty. The 10-map averages and the stability test used `libavoid-rust`. Stability was measured with 40 random changes per map, each routed afresh. The test code isn't kept in the repo.
