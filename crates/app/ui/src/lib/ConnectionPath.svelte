<script lang="ts">
  // A connection drawn with its countdown and mass on the line. Its life
  // state (fresh, EOL, likely expired) is worked out against the local
  // tick, so it changes without a push from Rust.
  import { EdgeLabel, type EdgeProps } from "@xyflow/svelte";
  import { clock } from "./clock.svelte";
  import { isConflicted } from "./conflict";
  import type { ConnectionPath } from "./flow";
  import { getOpenLine } from "./openLine";
  import LineLabel from "./LineLabel.svelte";
  import MapLine from "./MapLine.svelte";
  import { getPlayback } from "./playback.svelte";
  import { getWebLines } from "./webLines.svelte";
  import { lifeState } from "./wormhole";
  import { signatures } from "../prototype/signatures.svelte"; // PROTOTYPE #805

  let { id, data }: EdgeProps<ConnectionPath> = $props();

  const playback = getPlayback();
  const web = getWebLines();
  const drawn = $derived(playback.line(id, data!));
  const line = $derived(data!.line);
  const life = $derived(lifeState(line, clock.now));
  const mass = $derived(line.reported.mass?.mass ?? null);
  // A sig on this line is claimed for another connection too (spec #100 §9).
  const conflict = $derived(isConflicted(line));
  // One mark for a conflict or a warning (#261): facts that can't all be
  // true. The size leads, in the inferred style when inferred (#259).
  const said = $derived(web.label(line, clock.now, { conflict }));
  // PROTOTYPE #805
  const sig = $derived(signatures.on(id));
  const tags = $derived(signatures.tags(id));
  const labelled = $derived({ ...drawn, label: signatures.behind(drawn.label, drawn.route, tags) });
  const label = $derived(sig === null ? said : { ...(said ?? { mark: "", size: null, rest: "" }), sig });
  // An import's label dims with it, and lights up with it on hover, next to
  // the selected system or on the picked route (spec #131 §12.2): labels are drawn apart from
  // their line, so the line's state is carried over.
  const imported = $derived(line.eve_scout_entry !== null);
  let hovered = $state(false);
  // The label opens the connection and lights up its line as the line
  // itself does: off the middle, it isn't over its line (#255).
  const open = getOpenLine();
  const lit = $derived(hovered || data!.nearSelected === true || data!.onRoute === true);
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
{#each tags as tag (tag.end)}
  {@const at = signatures.spotOf(tag, drawn.route)}
  <EdgeLabel
    x={at.x}
    y={at.y}
    style="translate: {at.shift[0]}% {at.shift[1]}%{drawn.labelOpacity < 1 ? `; --opacity: ${drawn.labelOpacity}` : ""}"
    onclick={() => open(id)}
    onpointerenter={() => (hovered = true)}
    onpointerleave={() => (hovered = false)}
    title={tag.title}
    class={["connection-label", "opens", "proto-tag", imported && "imported", lit && "near-selected", data!.kept && "kept"]}
  >
    <b>{tag.sig}</b>{#if tag.back}{" "}↩{tag.back}{/if}
  </EdgeLabel>
{/each}
<LineLabel
  line={labelled}
  {label}
  onclick={() => open(id)}
  bind:hovered
  class={[
    "connection-label",
    "opens",
    "life-" + life,
    conflict && "conflict",
    imported && "imported",
    lit && "near-selected",
    data!.kept && "kept",
  ]}
/>

<style>
  /* PROTOTYPE #805 */
  :global(.proto-tag) {
    font-family: ui-monospace, monospace;
    line-height: 12px;
    white-space: nowrap;
    z-index: 1;
  }

  :global(.proto-tag) b {
    color: var(--text);
  }
</style>
