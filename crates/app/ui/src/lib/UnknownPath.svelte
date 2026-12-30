<script lang="ts">
  // The line from a system to one of its unknown systems (#102, #103):
  // drawn like a connection (countdown label, EOL colour, mass width) but
  // dashed. With nothing to go on it has no label. Its label is a
  // connection's: an inferred size is in the inferred style (#258).
  import type { EdgeProps } from "@xyflow/svelte";
  import { clock } from "./clock.svelte";
  import type { UnknownPath } from "./flow";
  import { getOpenConnection } from "./openConnection";
  import LineLabel from "./LineLabel.svelte";
  import MapLine from "./MapLine.svelte";
  import { getPlayback } from "./playback.svelte";
  import { getWebLines } from "./webLines.svelte";
  import { lifeState } from "./wormhole";

  let { id, data }: EdgeProps<UnknownPath> = $props();

  const playback = getPlayback();
  const web = getWebLines();
  const open = getOpenConnection();
  const drawn = $derived(playback.line(id, data!));
  const unknown = $derived(data!.unknown);
  const life = $derived(lifeState(unknown, clock.now));
  // Led by a ⚠ when facts about its wormhole can't all be true (#261).
  const label = $derived(web.label(unknown, clock.now));
  const mass = $derived(unknown.reported.mass?.mass ?? null);
  // Only the web's can be pointed at (#688 D21).
  let hovered = $state(false);
</script>

<MapLine
  {id}
  line={drawn}
  class={["unknown-line", "life-" + life, mass && "mass-" + mass.toLowerCase()]}
  bind:hovered
/>
<LineLabel
  line={drawn}
  {label}
  onclick={() => open(id)}
  class={["connection-label", "life-" + life]}
  bind:hovered
/>
