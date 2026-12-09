<script lang="ts">
  // Characters that aren't on a system card, ours and peers': offline, or
  // in a system the map doesn't show. A stale peer's shows its age.
  import type { PresenceEntry } from "./bindings";
  import { clock } from "./clock.svelte";
  import { staleText, isStale, shipText } from "./presence";

  let { entries }: { entries: PresenceEntry[] } = $props();
  const now = $derived(clock.now);
</script>

{#if entries.length > 0}
  <ul class="presence-list" aria-label="Characters not on the map">
    {#each entries as e (e.character_id)}
      {@const stale = isStale(e)}
      <li class:stale class:offline={!e.online} title={stale ? staleText(e, now) : undefined}>
        <span class="name">{e.name}</span>
        {#if !e.online}
          <span class="where">offline</span>
        {:else if e.system_name}
          <span class="where">{e.system_name}</span>
        {/if}
        {#if shipText(e) !== ""}<span class="ship">{shipText(e)}</span>{/if}
        {#if stale && !e.ours}<span class="age">{staleText(e, now)}</span>{/if}
      </li>
    {/each}
  </ul>
{/if}

<style>
  .presence-list {
    display: flex;
    flex-wrap: wrap;
    gap: 0.25rem 0.75rem;
    margin: 0;
    padding: 0;
    list-style: none;
    font-size: 13px;
  }

  li {
    display: flex;
    gap: 0.35rem;
    align-items: baseline;
  }

  li.stale,
  li.offline {
    opacity: 0.55;
  }

  .name {
    font-weight: 600;
    color: var(--accent);
  }

  .where {
    font-weight: 600;
  }

  .ship,
  .age {
    color: var(--muted);
  }
</style>
