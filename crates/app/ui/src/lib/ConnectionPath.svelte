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
  import { isConflicted } from "./conflict";
  import type { ConnectionPath } from "./flow";
  import { lifeState, mapLabel, warningMark } from "./wormhole";

  let {
    id,
    data,
    sourceX,
    sourceY,
    targetX,
    targetY,
    sourcePosition,
    targetPosition,
  }: EdgeProps<ConnectionPath> = $props();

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
  // The size leads, in the inferred style when inferred (#259).
  const label = $derived(mapLabel(line, clock.now));
  const mass = $derived(line.reported.mass?.mass ?? null);
  // A sig on this line is claimed for another connection too (spec #100 §9).
  const conflict = $derived(isConflicted(line));
  // One mark for a conflict or a warning (#261): facts that can't all be
  // true.
  const mark = $derived(warningMark({ conflict, warning: line.warning }));
  const shown = $derived(mark !== "" || label.size !== null || label.rest !== "");
  // An import's label dims with it, and lights up with it on hover or next
  // to the selected system (spec #131 §12.2): labels are drawn apart from
  // their line, so the line's state is carried over.
  const imported = $derived(line.eve_scout_entry !== null);
  let hovered = $state(false);
  const lit = $derived(hovered || data!.nearSelected === true);
</script>

<BaseEdge
  {id}
  path={geometry[0]}
  class={["life-" + life, mass && "mass-" + mass.toLowerCase(), conflict && "conflict"]}
  onpointerenter={() => (hovered = true)}
  onpointerleave={() => (hovered = false)}
/>
{#if shown}
  <EdgeLabel
    x={geometry[1]}
    y={geometry[2]}
    class={[
      "connection-label",
      "life-" + life,
      conflict && "conflict",
      imported && "imported",
      lit && "near-selected",
    ]}
  >
    {#if mark !== ""}<span class="warn-mark">{mark}</span>{" "}{/if}{#if label.size !== null}<span
        class:inferred={label.size.inferred}>{label.size.text}</span
      >{#if label.rest !== ""}{" · "}{/if}{/if}{label.rest}
  </EdgeLabel>
{/if}

<style>
  .warn-mark {
    color: var(--danger);
  }

  /* An inferred size (#259): italic with a dotted underline. */
  .inferred {
    font-style: italic;
    text-decoration: underline dotted;
    text-underline-offset: 2px;
  }
</style>
