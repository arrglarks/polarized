<script lang="ts">
  // One line of text above each chain that nothing anchors (D11 of #745). It
  // moves and fades with the chain's topmost card.
  import { ViewportPortal } from "@xyflow/svelte";
  import { clock } from "./clock.svelte";
  import type { MapNode } from "./flow";
  import { keptText } from "./keptChains";
  import { getPlayback } from "./playback.svelte";

  let { nodes }: { nodes: MapNode[] } = $props();

  const playback = getPlayback();
</script>

<ViewportPortal target="front">
  {#each nodes as { id, position, data } (id)}
    {#if data.keptBy}
      {@const moving = playback.moving?.cards[id]}
      {@const { x, y } = moving ?? position}
      <p class="kept-chain" style:translate="{x}px {y}px" style:opacity={moving?.opacity}>
        {keptText(data.keptBy, clock.now)}
      </p>
    {/if}
  {/each}
</ViewportPortal>

<style>
  /* Not dimmed with the cards, and it lets clicks through to what it is over. */
  .kept-chain {
    position: absolute;
    top: -24px;
    left: 0;
    margin: 0;
    font-size: 12px;
    line-height: 20px;
    font-weight: 600;
    white-space: nowrap;
    color: var(--text);
    pointer-events: none;
  }
</style>
