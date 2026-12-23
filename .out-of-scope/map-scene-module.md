# A map scene module

`MapView.svelte` composes the map's drawing steps itself. There is no separate module that takes the map view, presence, outline and clock, gives back nodes and edges, and owns the steps' order and what triggers a new layout.

## Why this is out of scope

The steps (`folded`, then `flowGraph`, `withImports`, `withOutline`, `withRemoval`, `withCharacters` and `keepMeasured`) are already pure functions with their own tests. What a module would add is ownership of how they are put together, and that is worth little:

- **It has one caller.** The module would replace about 40 lines in `MapView.svelte` and be used nowhere else.
- **The order hardly matters.** Folding and `flowGraph` come first. Each step after them sets its own classes or data fields and leaves the rest alone, so they can run in any order.
- **Another layer doesn't need it.** Something new drawn on the cards can work as characters do: one more step in the full layout, and one small effect that re-applies it without laying the map out again.

What we accept instead: a step can be left out of the full layout, as `keepMeasured` once was (458e06a), and no unit test covers the whole sequence or its triggers.

Revisit this if a second caller needs the same nodes and edges, or if a new layer can't be added as one more independent step.

## Prior requests

- #442: "Fold MapView's drawing steps into one map scene module"
