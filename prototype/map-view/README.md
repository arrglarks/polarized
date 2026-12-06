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
