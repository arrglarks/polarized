<script lang="ts">
  // The line from a system to one of its unknown systems (#102, #103):
  // drawn like a connection (countdown label, EOL colour, mass width) but
  // dashed. With nothing to go on it has no label. Its label is a
  // connection's: an inferred size is in the inferred style (#258).
  import type { EdgeProps } from "@xyflow/svelte";
  import { clock } from "./clock.svelte";
  import type { UnknownPath } from "./flow";
  import LineLabel from "./LineLabel.svelte";
  import MapLine from "./MapLine.svelte";
  import { getPlayback } from "./playback.svelte";
  import { lifeState, lineLabel } from "./wormhole";

  let { id, data }: EdgeProps<UnknownPath> = $props();

  const playback = getPlayback();
  const drawn = $derived(playback.line(id, data!));
  const unknown = $derived(data!.unknown);
  const life = $derived(lifeState(unknown, clock.now));
  // Led by a ⚠ when facts about its wormhole can't all be true (#261).
  const label = $derived(lineLabel(unknown, clock.now));
  const mass = $derived(unknown.reported.mass?.mass ?? null);
</script>

<MapLine
  {id}
  line={drawn}
  class={["unknown-line", "life-" + life, mass && "mass-" + mass.toLowerCase()]}
/>
<LineLabel line={drawn} {label} class={["connection-label", "life-" + life]} />
