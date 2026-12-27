<script lang="ts">
  // Under a card, where the picked route leaves it by gate (spec #614, B7):
  // "7 gates → 1DQ1-A". Over whatever is below, and no click lands on it.
  let { exits }: { exits: readonly string[] | undefined } = $props();
</script>

{#if exits && exits.length > 0}
  <div class="exit-tags">
    {#each exits as exit (exit)}<div>{exit}</div>{/each}
  </div>
{/if}

<style>
  .exit-tags {
    position: absolute;
    top: calc(100% + 1px);
    left: 8px;
    display: grid;
    justify-items: start;
    gap: 1px;
    pointer-events: none;
  }

  .exit-tags > div {
    padding: 0 6px;
    border-radius: 4px;
    background: var(--accent);
    color: var(--accent-text);
    font-size: 11px;
    font-weight: 600;
    line-height: 16px;
    white-space: nowrap;
  }

  /* Over the cards beside it too, the selected one included, which Svelte
     Flow raises by 1000. */
  :global(.svelte-flow__node:has(.exit-tags)) {
    z-index: 1001 !important;
  }
</style>
