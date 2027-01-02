<script lang="ts">
  // A connection drawn with its time left and mass on the line, and the
  // signature that leads into the system it runs to (#805): in the web, at
  // both of its ends (#806). Its life state (fresh, EOL, likely expired) is
  // worked out against the local tick, so it changes without a push from Rust.
  import type { EdgeProps } from "@xyflow/svelte";
  import { clock } from "./clock.svelte";
  import { isConflicted } from "./conflict";
  import type { ConnectionPath } from "./flow";
  import { shownParts } from "./lineParts";
  import { getOpenLine } from "./openLine";
  import LineLabel from "./LineLabel.svelte";
  import LineLabelText from "./LineLabelText.svelte";
  import MapLine from "./MapLine.svelte";
  import { LINE_ENDS, signatureSpot } from "./picture";
  import { getPlayback } from "./playback.svelte";
  import { lifeState, shortLabel } from "./wormhole";

  let { id, data }: EdgeProps<ConnectionPath> = $props();

  const playback = getPlayback();
  const drawn = $derived(playback.line(id, data!));
  const line = $derived(data!.line);
  const life = $derived(lifeState(line, clock.now));
  const mass = $derived(line.reported.mass?.mass ?? null);
  // A sig on this line is claimed for another connection too (spec #100 §9).
  const conflict = $derived(isConflicted(line));
  // One mark for a conflict or a warning (#261): facts that can't all be
  // true. The size leads, in the inferred style when inferred (#259).
  const parts = $derived(shownParts());
  const label = $derived(shortLabel(line, clock.now, { conflict, parts }));
  // An import's label dims with it, and lights up with it on hover, next to
  // the selected system or on the picked route (spec #131 §12.2): labels are drawn apart from
  // their line, so the line's state is carried over. So are its signatures.
  const imported = $derived(line.eve_scout_entry !== null);
  let hovered = $state(false);
  // The label opens the connection and lights up its line as the line
  // itself does: off the middle, it isn't over its line (#255).
  const open = getOpenLine();
  const lit = $derived(hovered || data!.nearSelected === true || data!.onRoute === true);
  const emphasis = $derived([imported && "imported", lit && "near-selected", data!.kept && "kept"]);
</script>

<MapLine
  {id}
  line={drawn}
  class={[
    "life-" + life,
    mass && "mass-" + mass.toLowerCase(),
    conflict && "conflict",
    hovered && "lit",
  ]}
  bind:hovered
/>
{#if label !== null}
  <LineLabel
    line={drawn}
    onclick={() => open(id)}
    bind:hovered
    class={["connection-label", "opens", "life-" + life, conflict && "conflict", emphasis]}
  >
    <LineLabelText {label} />
  </LineLabel>
{/if}
<!-- Switched off, they go at once, and not with the web's next picture (#586). -->
{#each parts.signature ? LINE_ENDS : [] as end (end)}
  {@const signature = drawn.signatures?.[end]}
  {#if signature}
    <LineLabel
      line={drawn}
      spot={signatureSpot(drawn, end)}
      title={signature.title}
      onclick={() => open(id)}
      bind:hovered
      class={["line-signature", emphasis]}
    >
      {signature.text}
    </LineLabel>
  {/if}
{/each}
