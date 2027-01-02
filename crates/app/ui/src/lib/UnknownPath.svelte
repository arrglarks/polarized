<script lang="ts">
  // The line from a system to one of its unknown systems (#102, #103):
  // drawn like a connection (time left on its label, EOL colour, mass width) but
  // dashed. With nothing to go on it has no label. Its label is a
  // connection's: an inferred size is in the inferred style (#258).
  import type { EdgeProps } from "@xyflow/svelte";
  import { clock } from "./clock.svelte";
  import type { UnknownPath } from "./flow";
  import LineLabel from "./LineLabel.svelte";
  import LineLabelText from "./LineLabelText.svelte";
  import { shownParts } from "./lineParts";
  import MapLine from "./MapLine.svelte";
  import { getOpenLine } from "./openLine";
  import { getPlayback } from "./playback.svelte";
  import { lifeState, shortLabel } from "./wormhole";

  let { id, data }: EdgeProps<UnknownPath> = $props();

  const playback = getPlayback();
  const open = getOpenLine();
  const drawn = $derived(playback.line(id, data!));
  const unknown = $derived(data!.unknown);
  const life = $derived(lifeState(unknown, clock.now));
  // Led by a ⚠ when facts about its wormhole can't all be true (#261).
  const label = $derived(shortLabel(unknown, clock.now, { parts: shownParts() }));
  const mass = $derived(unknown.reported.mass?.mass ?? null);
  let hovered = $state(false);
</script>

<MapLine
  {id}
  line={drawn}
  class={["unknown-line", "life-" + life, mass && "mass-" + mass.toLowerCase()]}
  bind:hovered
/>
{#if label !== null}
  <LineLabel
    line={drawn}
    onclick={() => open(id)}
    class={["connection-label", "opens", "life-" + life, data!.kept && "kept"]}
    bind:hovered
  >
    <LineLabelText {label} />
  </LineLabel>
{/if}
