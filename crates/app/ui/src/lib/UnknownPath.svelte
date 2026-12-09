<script lang="ts">
  // The line from a system to one of its unknown systems (#102): dashed,
  // with no label while nothing is known about the hole.
  import { BaseEdge, getBezierPath, type EdgeProps } from "@xyflow/svelte";
  import type { UnknownPath } from "./flow";

  let {
    id,
    sourceX,
    sourceY,
    targetX,
    targetY,
    sourcePosition,
    targetPosition,
  }: EdgeProps<UnknownPath> = $props();

  const path = $derived(
    getBezierPath({
      sourceX,
      sourceY,
      targetX,
      targetY,
      sourcePosition,
      targetPosition,
    })[0],
  );
</script>

<BaseEdge {id} {path} class="unknown-line" />
