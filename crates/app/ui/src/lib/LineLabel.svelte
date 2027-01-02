<script lang="ts">
  // A label of a line on the map: what the line says, where the layout puts it
  // (#688 §10), or the signature in front of the card it leads to (#805). Or
  // where a playing update has it. Its content, classes and events go to its element.
  import { EdgeLabel, type EdgeLabelProps } from "@xyflow/svelte";
  import type { LabelSpot } from "./picture";
  import type { DrawnLine } from "./playback.svelte";

  let {
    line,
    spot = line.label,
    hovered = $bindable(),
    children,
    ...rest
  }: Omit<EdgeLabelProps, "x" | "y" | "style"> & {
    line: DrawnLine;
    spot?: LabelSpot | null;
    hovered: boolean;
  } = $props();

  const fade = $derived(line.labelOpacity < 1 ? `; --opacity: ${line.labelOpacity}` : "");
</script>

{#if spot !== null}
  <EdgeLabel
    x={spot.x}
    y={spot.y}
    style="translate: {spot.shift[0]}% {spot.shift[1]}%{fade}"
    onpointerenter={() => (hovered = true)}
    onpointerleave={() => (hovered = false)}
    {...rest}
  >
    {@render children?.()}
  </EdgeLabel>
{/if}
