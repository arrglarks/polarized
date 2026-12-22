<script lang="ts">
  // How many of the map's characters are online and offline, ours and
  // peers'. Each count opens a list of them; a stale one is greyed out, and
  // a peer's shows its age. Whoever is in a system the map shows is on its
  // card as well.
  import type { PresenceEntry } from "./bindings";
  import { clock } from "./clock.svelte";
  import DisclosureMenu from "./DisclosureMenu.svelte";
  import MenuPanel from "./MenuPanel.svelte";
  import { offlineText, shipText, staleText, whereText, type OfflineLine } from "./presence";

  let { online, offline }: { online: PresenceEntry[]; offline: OfflineLine[] } = $props();
  const now = $derived(clock.now);
</script>

{#snippet age(reported: PresenceEntry | null)}
  {#if reported?.stale && !reported.ours}
    <span class="age">{staleText(reported, now)}</span>
  {/if}
{/snippet}

<div class="counts">
  <DisclosureMenu>
    {#snippet toggle(attrs)}
      <button {...attrs} class="online-count" title="Characters online in this map">
        {online.length} online
      </button>
    {/snippet}
    {#snippet children()}
      <MenuPanel label="Online characters" name="online-panel" width="22rem" takesFocus>
        {#if online.length === 0}
          <p>Nobody is online.</p>
        {:else}
          <ul>
            {#each online as e (e.character_id)}
              <li class:stale={e.stale} title={e.stale ? staleText(e, now) : undefined}>
                <span class="name">{e.name}</span>
                {#if whereText(e) !== ""}<span class="where">{whereText(e)}</span>{/if}
                {#if shipText(e) !== ""}<span class="ship">{shipText(e)}</span>{/if}
                {@render age(e)}
              </li>
            {/each}
          </ul>
        {/if}
      </MenuPanel>
    {/snippet}
  </DisclosureMenu>
  <DisclosureMenu>
    {#snippet toggle(attrs)}
      <button {...attrs} class="offline-count" title="Characters in this map that are offline">
        {offline.length} offline
      </button>
    {/snippet}
    {#snippet children()}
      <MenuPanel label="Offline characters" name="offline-panel" width="22rem" takesFocus>
        {#if offline.length === 0}
          <p>Nobody is offline.</p>
        {:else}
          <ul>
            {#each offline as c (c.character_id)}
              {@const stale = c.reported?.stale ?? false}
              <li class:stale title={c.reported && stale ? staleText(c.reported, now) : undefined}>
                <span class="name">{c.name}</span>
                <span class="since">{offlineText(c, now)}</span>
                {@render age(c.reported)}
              </li>
            {/each}
          </ul>
        {/if}
      </MenuPanel>
    {/snippet}
  </DisclosureMenu>
</div>

<style>
  .counts {
    display: flex;
    gap: 0.5rem;
    align-self: center;
  }

  button {
    white-space: nowrap;
    font-variant-numeric: tabular-nums;
  }

  ul {
    display: grid;
    gap: 0.35rem;
    margin: 0;
    padding: 0;
    list-style: none;
    font-size: 0.867rem;
  }

  li {
    display: flex;
    flex-wrap: wrap;
    gap: 0 0.35rem;
    align-items: baseline;
  }

  li.stale {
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
  .since,
  .age,
  p {
    color: var(--muted);
  }

  p {
    margin: 0;
  }
</style>
