<script lang="ts">
  // A connection drawn with its countdown and mass on the line. Its life
  // state (fresh, EOL, likely expired) is worked out against the local
  // tick, so it changes without a push from Rust.
  import { BaseEdge, EdgeLabel, type EdgeProps } from "@xyflow/svelte";
  import { clock } from "./clock.svelte";
  import { isConflicted } from "./conflict";
  import type { ConnectionPath } from "./flow";
  import { getOpenConnection } from "./openConnection";
  import LineLabelText from "./LineLabelText.svelte";
  import { svgPath } from "./picture";
  import { lifeState, lineLabel } from "./wormhole";

  let { id, data }: EdgeProps<ConnectionPath> = $props();

  // Where the layout puts the label (#688 §10).
  const spot = $derived(data!.label);
  const line = $derived(data!.line);
  const life = $derived(lifeState(line, clock.now));
  const mass = $derived(line.reported.mass?.mass ?? null);
  // A sig on this line is claimed for another connection too (spec #100 §9).
  const conflict = $derived(isConflicted(line));
  // One mark for a conflict or a warning (#261): facts that can't all be
  // true. The size leads, in the inferred style when inferred (#259).
  const label = $derived(lineLabel(line, clock.now, { conflict }));
  // An import's label dims with it, and lights up with it on hover, next to
  // the selected system or on the picked route (spec #131 §12.2): labels are drawn apart from
  // their line, so the line's state is carried over.
  const imported = $derived(line.eve_scout_entry !== null);
  let hovered = $state(false);
  // The label opens the connection and lights up its line as the line
  // itself does: off the middle, it isn't over its line (#255).
  const open = getOpenConnection();
  const lit = $derived(hovered || data!.nearSelected === true || data!.onRoute === true);
</script>

<BaseEdge
  {id}
  path={svgPath(data!.route)}
  class={[
    "life-" + life,
    mass && "mass-" + mass.toLowerCase(),
    conflict && "conflict",
    hovered && "lit",
  ]}
  onpointerenter={() => (hovered = true)}
  onpointerleave={() => (hovered = false)}
/>
{#if label !== null && spot !== null}
  <EdgeLabel
    x={spot.x}
    y={spot.y}
    style="translate: {spot.shift[0]}% {spot.shift[1]}%"
    onclick={() => open(id)}
    onpointerenter={() => (hovered = true)}
    onpointerleave={() => (hovered = false)}
    class={[
      "connection-label",
      "opens",
      "life-" + life,
      conflict && "conflict",
      imported && "imported",
      lit && "near-selected",
    ]}
  >
    <LineLabelText {label} />
  </EdgeLabel>
{/if}
