# PROTOTYPE: map view, Svelte Flow vs Cytoscape.js

Throwaway code for the wayfinder ticket [Prototype: map view with Svelte Flow vs Cytoscape.js](https://github.com/arrglarks/polarized/issues/16). This branch is never merged.

```sh
cd prototype/map-view && npm install && npm run dev
```

Open the printed URL. `←`/`→` or the bottom pill switch variants (`?variant=`):

| Key | Variant |
| --- | --- |
| A | Svelte Flow: full map (HTML/CSS system cards, minimap, controls) |
| B | Cytoscape.js: full map (canvas nodes, Cytoscape stylesheet) |
| C | Svelte Flow: compact overlay (480×340 translucent window) |
| D | Cytoscape.js: compact overlay |

The toolbar sets the system count (`?n=`: 25 is a realistic busy chain; 100/300/1000 are stress tests), re-runs auto-layout (dagre, left to right from home; the same function feeds both libraries), and toggles live updates (four connection or sig changes per second). The FPS meter and "first render" time are shown in the toolbar.

Drag systems around to judge dragging; pan and zoom with the mouse.

## Baseline: headless Chromium on a Raspberry Pi 5 (not WebKitGTK)

| n | Variant | First render | Pan/drag | Live updates |
| --- | --- | --- | --- | --- |
| 25 | A Svelte Flow | 313 ms | 60 fps | 60 fps |
| 25 | B Cytoscape | 184 ms | 60 fps | 60 fps |
| 100 | A Svelte Flow | 398 ms | 57 fps (worst 33 ms) | 60 fps |
| 100 | B Cytoscape | 214 ms | 60 fps | 60 fps |
| 300 | A Svelte Flow | 1094 ms | 26 fps (worst 117 ms) | 56 fps |
| 300 | B Cytoscape | 645 ms | 60 fps | 60 fps |
| 1000 | A Svelte Flow | 3152 ms | 14 fps (worst 200 ms) | 57 fps |
| 1000 | B Cytoscape | 1985 ms | 60 fps | 54 fps |

## Headless WebKit on a Raspberry Pi 5

Playwright's WebKit build, headless. Headless Playwright uses the **WPE** port, not GTK: the same WebCore and JavaScriptCore as WebKitGTK, but a different platform layer, with software rendering on a slow ARM board. Read these as a pessimistic proxy for Tauri's WebKitGTK, not as Tauri numbers. These are warm runs, the median of three, rounded.

| n | Variant | First render | Pan/drag | Live updates |
| --- | --- | --- | --- | --- |
| 25 | A Svelte Flow, full | ~230–440 ms | 54–56 fps (worst ~70 ms) | ~60 fps |
| 25 | B Cytoscape, full | ~360–440 ms | 44–52 fps (worst ~120 ms) | ~54 fps (worst ~75 ms) |
| 25 | C Svelte Flow, overlay | ~200 ms | 57–59 fps | 63 fps |
| 25 | D Cytoscape, overlay | ~260 ms | 60 fps | 63 fps |
| 100 | A Svelte Flow, full | ~510 ms | 48 fps (worst ~97 ms) | 62 fps |
| 100 | B Cytoscape, full | ~650 ms | 40–52 fps (worst ~95 ms) | ~50 fps (worst ~87 ms) |
| 300 | A Svelte Flow, full | ~1.2 s | 19 fps (worst 280 ms) | 59 fps |
| 300 | B Cytoscape, full | ~1.3 s | 52 fps | 41 fps |
| 1000 | A Svelte Flow, full | ~2.9 s | 5 fps | 61 fps |
| 1000 | B Cytoscape, full | ~3.6 s | 50 fps | 25 fps |

Screenshots in WebKit at 25 systems are in `screenshots/`. To reproduce, run `bench.mjs` (it needs `playwright` and the preview server on port 4173).
