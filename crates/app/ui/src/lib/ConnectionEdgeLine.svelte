<script lang="ts">
  // A connection drawn with its countdown and mass on the line. Its life
  // state (fresh, EOL, likely expired) is worked out against the local
  // tick, so it changes without a push from Rust.
  import {
    BaseEdge,
    EdgeLabel,
    getBezierPath,
    type EdgeProps,
  } from "@xyflow/svelte";
  import { clock } from "./clock.svelte";
  import type { ConnectionEdge } from "./flow";
  import { connectionLabel, lifeState } from "./wormhole";

  let {
    id,
    data,
    sourceX,
    sourceY,
    targetX,
    targetY,
    sourcePosition,
    targetPosition,
  }: EdgeProps<ConnectionEdge> = $props();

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
  const line = $derived(data!.line);
  const life = $derived(lifeState(line, clock.now));
  const text = $derived(connectionLabel(line, clock.now));
  const mass = $derived(line.reported.mass?.mass ?? null);
</script>

<BaseEdge
  {id}
  path={geometry[0]}
  class={["life-" + life, mass && "mass-" + mass.toLowerCase()]}
/>
{#if text !== ""}
  <EdgeLabel
    x={geometry[1]}
    y={geometry[2]}
    class={["connection-label", "life-" + life]}
  >
    {text}
  </EdgeLabel>
{/if}
