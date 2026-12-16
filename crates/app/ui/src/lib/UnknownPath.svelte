<script lang="ts">
  // The line from a system to one of its unknown systems (#102, #103):
  // drawn like a connection (countdown label, EOL colour, mass width) but
  // dashed. With nothing to go on it has no label.
  import {
    BaseEdge,
    EdgeLabel,
    getBezierPath,
    type EdgeProps,
  } from "@xyflow/svelte";
  import { clock } from "./clock.svelte";
  import type { UnknownPath } from "./flow";
  import { connectionLabel, lifeState, warningMark } from "./wormhole";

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
  const text = $derived(connectionLabel(unknown, clock.now, { onMap: true }));
  const mass = $derived(unknown.reported.mass?.mass ?? null);
  // Facts about its wormhole that can't all be true (#261).
  const mark = $derived(warningMark({ conflict: false, warning: unknown.warning }));
</script>

<BaseEdge
  {id}
  path={geometry[0]}
  class={["unknown-line", "life-" + life, mass && "mass-" + mass.toLowerCase()]}
/>
{#if mark !== "" || text !== ""}
  <EdgeLabel
    x={geometry[1]}
    y={geometry[2]}
    class={["connection-label", "life-" + life]}
  >
    {#if mark !== ""}<span class="warn-mark">{mark}</span>{#if text !== ""}{" "}{/if}{/if}{text}
  </EdgeLabel>
{/if}

<style>
  .warn-mark {
    color: var(--danger);
  }
</style>
