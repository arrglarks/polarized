<script lang="ts">
  // One line of the map, whatever it stands for: drawn where a playing
  // update has it, over a green band while it is marked as new (#688 D39).
  // In the web it can have gaps, and glows while it or its label is pointed
  // at (#688 D20, D21). Both that and a click take the whole line, 20 px
  // wide: its stroke isn't seen, but without one WebKit takes a straight line
  // across or down to have no width, and to be nowhere (#731).
  import { BaseEdge } from "@xyflow/svelte";
  import type { ComponentProps } from "svelte";
  import { svgPath } from "./picture";
  import { getPlayback, type DrawnLine } from "./playback.svelte";
  import { getWebLines } from "./webLines.svelte";

  let {
    id,
    line,
    class: className,
    hovered = $bindable(),
  }: { id: string; line: DrawnLine; class: ComponentProps<typeof BaseEdge>["class"]; hovered: boolean } = $props();

  const playback = getPlayback();
  const web = getWebLines();
  const whole = $derived(svgPath(line.route));
  const glows = $derived(hovered && web.glow);
  const style = $derived(line.opacity < 1 ? `--opacity: ${line.opacity}` : undefined);
</script>

{#if playback.marked.has(id)}<path class="mark" d={whole} {style} />{/if}
{#if glows}<path class="glow" d={whole} />{/if}
<BaseEdge {id} path={glows ? whole : web.path(id, line.route)} interactionWidth={0} {style} class={className} />
<path
  class="svelte-flow__edge-interaction"
  d={whole}
  fill="none"
  stroke="transparent"
  stroke-opacity="0"
  stroke-width="20"
  role="presentation"
  onpointerenter={() => (hovered = true)}
  onpointerleave={() => (hovered = false)}
/>
