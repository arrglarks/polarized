<script lang="ts">
  // The line from an EVE-Scout hub to its folded dead ends' card: drawn
  // thick in EVE-Scout's blue, with no countdown, and not clickable.
  import type { EdgeProps } from "@xyflow/svelte";
  import type { GroupPath } from "./flow";
  import MapLine from "./MapLine.svelte";
  import { getPlayback } from "./playback.svelte";

  let { id, data }: EdgeProps<GroupPath> = $props();

  const playback = getPlayback();
</script>

<MapLine {id} line={playback.line(id, data!)} class="group-line" />
