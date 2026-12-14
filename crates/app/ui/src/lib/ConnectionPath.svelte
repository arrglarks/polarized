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
  import { connectionLabel, lifeState } from "./wormhole";
  import { sourceOf, variant } from "../prototype/eveScout";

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
  const text = $derived(connectionLabel(line, clock.now, { onMap: true }));
  const mass = $derived(line.reported.mass?.mass ?? null);
  // A sig on this line is claimed for another connection too (spec #100 §9).
  const conflict = $derived(isConflicted(line));
  // PROTOTYPE (#227)
  const group = $derived(id.startsWith("group:"));
  const imported = $derived(!group && sourceOf(line) !== null);
  const label = $derived(
    group
      ? ""
      : [conflict ? "⚠" : "", imported && variant === "A" ? "ES" : "", text]
          .filter((p) => p !== "")
          .join(" "),
  );
</script>

<BaseEdge
  {id}
  path={geometry[0]}
  class={["life-" + life, mass && "mass-" + mass.toLowerCase(), conflict && "conflict"]}
/>
{#if label !== ""}
  <EdgeLabel
    x={geometry[1]}
    y={geometry[2]}
    class={["connection-label", "life-" + life, conflict && "conflict", imported && "imported"]}
  >
    {label}
  </EdgeLabel>
{/if}
