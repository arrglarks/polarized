<script lang="ts">
  // The line from an EVE-Scout hub to its folded dead ends' card: drawn
  // thick in EVE-Scout's blue, with no countdown, and not clickable.
  import { BaseEdge, getBezierPath, type EdgeProps } from "@xyflow/svelte";
  import type { GroupPath } from "./flow";

  let {
    id,
    sourceX,
    sourceY,
    targetX,
    targetY,
    sourcePosition,
    targetPosition,
  }: EdgeProps<GroupPath> = $props();

  const geometry = $derived(
    getBezierPath({ sourceX, sourceY, targetX, targetY, sourcePosition, targetPosition }),
  );
</script>

<BaseEdge {id} path={geometry[0]} class="group-line" />
