<script lang="ts">
  // The line from a system to one of its unknown systems (#102, #103):
  // drawn like a connection (countdown label, EOL colour, mass width) but
  // dashed. With nothing to go on it has no label. Its label is a
  // connection's: an inferred size is in the inferred style (#258).
  import { BaseEdge, EdgeLabel, type EdgeProps } from "@xyflow/svelte";
  import { clock } from "./clock.svelte";
  import type { UnknownPath } from "./flow";
  import LineLabelText from "./LineLabelText.svelte";
  import { svgPath } from "./picture";
  import { lifeState, lineLabel } from "./wormhole";

  let { id, data }: EdgeProps<UnknownPath> = $props();

  // Where the layout puts the label (#688 §10).
  const spot = $derived(data!.label);
  const unknown = $derived(data!.unknown);
  const life = $derived(lifeState(unknown, clock.now));
  // Led by a ⚠ when facts about its wormhole can't all be true (#261).
  const label = $derived(lineLabel(unknown, clock.now));
  const mass = $derived(unknown.reported.mass?.mass ?? null);
</script>

<BaseEdge
  {id}
  path={svgPath(data!.route)}
  class={["unknown-line", "life-" + life, mass && "mass-" + mass.toLowerCase()]}
/>
{#if label !== null && spot !== null}
  <EdgeLabel
    x={spot.x}
    y={spot.y}
    style="translate: {spot.shift[0]}% {spot.shift[1]}%"
    class={["connection-label", "life-" + life]}
  >
    <LineLabelText {label} />
  </EdgeLabel>
{/if}
