<script lang="ts">
  // The line from a system to one of its unknown systems (#102, #103):
  // drawn like a connection (countdown label, EOL colour, mass width) but
  // dashed. With nothing to go on it has no label. Its label is a
  // connection's: an inferred size is in the inferred style (#258).
  import {
    BaseEdge,
    EdgeLabel,
    getBezierPath,
    type EdgeProps,
  } from "@xyflow/svelte";
  import { clock } from "./clock.svelte";
  import type { UnknownPath } from "./flow";
  import LineLabelText from "./LineLabelText.svelte";
  import { lifeState, lineLabel } from "./wormhole";

  let {
    id,
    data,
    sourceX,
    sourceY,
    targetX,
    targetY,
    sourcePosition,
    targetPosition,
  }: EdgeProps<UnknownPath> = $props();

  const geometry = $derived(
    getBezierPath({
      sourceX,
      sourceY,
      targetX,
      targetY,
      sourcePosition,
      targetPosition,
    }),
  );
  const unknown = $derived(data!.unknown);
  const life = $derived(lifeState(unknown, clock.now));
  // Led by a ⚠ when facts about its wormhole can't all be true (#261).
  const label = $derived(lineLabel(unknown, clock.now));
  const mass = $derived(unknown.reported.mass?.mass ?? null);
</script>

<BaseEdge
  {id}
  path={geometry[0]}
  class={["unknown-line", "life-" + life, mass && "mass-" + mass.toLowerCase()]}
/>
{#if label !== null}
  <EdgeLabel
    x={geometry[1]}
    y={geometry[2]}
    class={["connection-label", "life-" + life]}
  >
    <LineLabelText {label} />
  </EdgeLabel>
{/if}
