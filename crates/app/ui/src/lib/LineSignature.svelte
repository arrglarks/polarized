<script lang="ts">
  // The signature that leads into a system, on the line in front of its card
  // (#805), where the tree puts it or where a playing update has the line's
  // end. It looks like the sig ID on an unknown system's card. Classes and
  // events go to its element.
  import { EdgeLabel, type EdgeLabelProps } from "@xyflow/svelte";
  import { signatureSpot } from "./picture";
  import type { DrawnLine } from "./playback.svelte";

  let {
    line,
    hovered = $bindable(),
    class: className,
    ...rest
  }: Omit<EdgeLabelProps, "x" | "y" | "style" | "children"> & { line: DrawnLine; hovered: boolean } = $props();

  const spot = $derived(signatureSpot(line));
  const fade = $derived(line.labelOpacity < 1 ? `; --opacity: ${line.labelOpacity}` : "");
</script>

{#if line.signature && spot !== null}
  <EdgeLabel
    x={spot.x}
    y={spot.y}
    style="translate: {spot.shift[0]}% {spot.shift[1]}%{fade}"
    title={line.signature.title}
    onpointerenter={() => (hovered = true)}
    onpointerleave={() => (hovered = false)}
    class={["line-signature", className]}
    {...rest}
  >
    {line.signature.text}
  </EdgeLabel>
{/if}
