<script lang="ts">
  // How to fly the picked route, in words (spec #614 B4, B5): its legs, each
  // with the system it ends in, then what to know before flying it. MapView
  // runs the clock that the time left goes by.
  import type { FullRoute } from "./bindings";
  import { clock } from "./clock.svelte";
  import { connectionText, legsOf, noteText } from "./route";

  let { route }: { route: FullRoute } = $props();
</script>

<ol class="legs" aria-label="Legs of the route">
  {#each legsOf(route.systems) as leg, i (i)}
    <li>
      {#if leg.kind === "gates"}
        {leg.text}
      {:else}
        {@const { sig, life, state } = connectionText(leg.connection, clock.now)}
        <span class="sig">{sig}</span>
        {#if state}· <span class="life-{life}">{state}</span>{/if}
      {/if}
      → <strong>{leg.to}</strong>
    </li>
  {/each}
</ol>
{#each route.notes as note (note.kind)}
  <p>{noteText(note)}</p>
{/each}

<style>
  ol {
    display: flex;
    flex-wrap: wrap;
    gap: 0.1rem 1rem;
    margin: 0;
    padding: 0 0.6rem 0.35rem;
    list-style: none;
    overflow-wrap: anywhere;
  }

  strong {
    font-weight: 600;
  }

  .sig {
    white-space: nowrap;
  }

  [class^="life-"] {
    color: var(--life-colour, inherit);
    font-weight: var(--life-weight, normal);
    /* So that the seconds don't move what comes after them. */
    font-variant-numeric: tabular-nums;
  }

  p {
    margin: 0;
    padding: 0 0.6rem 0.35rem;
    color: var(--eol-4h);
  }
</style>
