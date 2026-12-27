<script lang="ts">
  // The Destinations list (spec #614 §6): how far each destination is from
  // where the routes start. It is part of the main view, so Esc doesn't
  // close it (B8). Its place over the map is MapView's to give; a list too
  // long for that scrolls, and the rest of the box stays.
  import type { Destinations } from "./bindings";
  import DestinationLine from "./DestinationLine.svelte";
  import { startText } from "./destinations";

  let { destinations }: { destinations: Destinations } = $props();
  const start = $derived(startText(destinations));
</script>

<section aria-labelledby="destinations-heading">
  <header>
    <h2 id="destinations-heading">Destinations</h2>
  </header>
  {#if start !== null}<p>{start}</p>{/if}
  <ul>
    {#each destinations.list as destination (destination.system_id)}
      <DestinationLine {destination} {destinations} />
    {/each}
  </ul>
</section>

<style>
  section {
    display: flex;
    flex-direction: column;
    width: 17rem;
    max-width: 100%;
    min-height: 0;
    border: 1px solid var(--border);
    border-radius: 6px;
    background: var(--surface);
    font-size: 0.867rem;
  }

  header {
    display: flex;
    align-items: center;
    gap: 0.6rem;
    padding: 0.35rem 0.6rem;
  }

  h2 {
    flex: 1;
    margin: 0;
    font-size: inherit;
  }

  p {
    margin: 0;
    padding: 0 0.6rem 0.4rem;
    color: var(--muted);
    overflow-wrap: break-word;
  }

  ul {
    min-height: 0;
    max-height: 21rem;
    margin: 0;
    padding: 0;
    /* Its end doesn't scroll what is behind it. */
    overscroll-behavior: contain;
    overflow: hidden auto;
    list-style: none;
  }

  ul:not(:empty) {
    padding-bottom: 0.3rem;
  }
</style>
