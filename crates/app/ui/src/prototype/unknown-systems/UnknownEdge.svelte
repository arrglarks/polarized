<script lang="ts">
  // PROTOTYPE (#73): the line to an unknown system, dashed and unlabelled.
  import { BaseEdge, getBezierPath, type EdgeProps } from "@xyflow/svelte";
  let { id, sourceX, sourceY, targetX, targetY, sourcePosition, targetPosition }: EdgeProps =
    $props();
  const path = $derived(
    getBezierPath({ sourceX, sourceY, targetX, targetY, sourcePosition, targetPosition })[0],
  );
</script>

<BaseEdge {id} {path} class="unknown-line" />

<style>
  :global(.unknown-line) {
    stroke-dasharray: 2 4 !important;
    opacity: 0.6;
  }
</style>
