<script lang="ts">
  // The label of a line on the map, where the layout puts it (#688 §10), or
  // where a playing update has it. Classes and events go to its element.
  import { EdgeLabel, type EdgeLabelProps } from "@xyflow/svelte";
  import LineLabelText from "./LineLabelText.svelte";
  import type { DrawnLine } from "./playback.svelte";
  import type { LineText } from "./wormhole";

  let {
    line,
    label,
    hovered = $bindable(),
    ...rest
  }: Omit<EdgeLabelProps, "x" | "y" | "style" | "children"> & {
    line: DrawnLine;
    label: LineText | null;
    hovered: boolean;
  } = $props();

  const spot = $derived(line.label);
  const fade = $derived(line.labelOpacity < 1 ? `; --opacity: ${line.labelOpacity}` : "");
</script>

{#if label !== null && spot !== null}
  <EdgeLabel
    x={spot.x}
    y={spot.y}
    style="translate: {spot.shift[0]}% {spot.shift[1]}%{fade}"
    onpointerenter={() => (hovered = true)}
    onpointerleave={() => (hovered = false)}
    {...rest}
  >
    <LineLabelText {label} />
  </EdgeLabel>
{/if}
