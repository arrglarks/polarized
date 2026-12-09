<script lang="ts">
  // PROTOTYPE (#73) copy of lib/ConnectionPath.svelte: "EOL in" is hidden while EOL is more than the installation's EOL threshold away
  // (Installation.eol_threshold_minutes, stubbed at its 240 min default). A connection drawn with its countdown and mass on the line. Its life
  // state (fresh, EOL, likely expired) is worked out against the local
  // tick, so it changes without a push from Rust.
  import {
    BaseEdge,
    EdgeLabel,
    getBezierPath,
    type EdgeProps,
  } from "@xyflow/svelte";
  import { clock } from "../../lib/clock.svelte";
  import type { ConnectionPath } from "../../lib/flow";
  import { connectionLabel, lifeState } from "../../lib/wormhole";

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
  const EOL_THRESHOLD_MS = 240 * 60_000; // stub of Installation.eol_threshold_minutes
  const text = $derived(
    connectionLabel(line, clock.now)
      .split(" · ")
      .filter((p) => !(p.startsWith("EOL in") && line.estimate!.eol_at - clock.now > EOL_THRESHOLD_MS))
      .join(" · "),
  );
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
