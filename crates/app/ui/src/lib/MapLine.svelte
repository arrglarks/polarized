<script lang="ts">
  // One line of the map, whatever it stands for: drawn where a playing
  // update has it, over a green band while it is marked as new (#688 D39).
  import { BaseEdge } from "@xyflow/svelte";
  import type { ComponentProps } from "svelte";
  import { svgPath } from "./picture";
  import { getPlayback, type DrawnLine } from "./playback.svelte";

  let { id, line, ...rest }: Omit<ComponentProps<typeof BaseEdge>, "id" | "path" | "style"> & { id: string; line: DrawnLine } =
    $props();

  const playback = getPlayback();
  const path = $derived(svgPath(line.route));
  const style = $derived(line.opacity < 1 ? `--opacity: ${line.opacity}` : undefined);
</script>

{#if playback.marked.has(id)}<path class="mark" d={path} {style} />{/if}
<BaseEdge {id} {path} {style} {...rest} />
