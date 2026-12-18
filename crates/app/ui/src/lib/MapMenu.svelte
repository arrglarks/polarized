<script lang="ts">
  // The header's Map menu (spec #131 §12.6): renaming the active map, and
  // the shared switch "Import EVE-Scout connections" with when it last
  // changed. Any member flips it for everyone; Rust retires and restores
  // the imports.
  import { commands, type EveScoutImport, type MapEntry } from "./bindings";
  import { clock, useClock } from "./clock.svelte";
  import DisclosureMenu from "./DisclosureMenu.svelte";
  import { switchText } from "./eveScout";
  import { onMount } from "svelte";

  let {
    map,
    eveScoutImport,
    onRename,
    onError,
  }: {
    /** The active map's entry in the `maps` topic. */
    map: MapEntry;
    /** The active map's switch, `null` until its view has arrived. */
    eveScoutImport: EveScoutImport | null;
    onRename: () => void;
    onError: (e: unknown) => void;
  } = $props();

  let saving = $state(false);

  const changed = $derived(eveScoutImport ? switchText(eveScoutImport, clock.now) : null);

  onMount(() => useClock());

  function rename(close: () => void) {
    close();
    onRename();
  }

  async function setImport(on: boolean) {
    saving = true;
    try {
      await commands.setEveScoutImport(map.map_id, on);
    } catch (e) {
      onError(e);
    } finally {
      saving = false;
    }
  }
</script>

<DisclosureMenu>
  {#snippet toggle(attrs)}
    <button {...attrs} class="map-button">Map</button>
  {/snippet}
  {#snippet children(close)}
    <div class="map-panel" role="region" aria-label="Map {map.name}">
      <button class="rename" onclick={() => rename(close)} disabled={!map.arrived}>Rename…</button>
      <label class="switch">
        <input
          type="checkbox"
          checked={eveScoutImport?.on ?? true}
          disabled={eveScoutImport === null || saving}
          onchange={(e) => setImport(e.currentTarget.checked)}
        />
        Import EVE-Scout connections
      </label>
      {#if changed}
        <p class="changed">{changed}</p>
      {/if}
    </div>
  {/snippet}
</DisclosureMenu>

<style>
  .map-panel {
    position: absolute;
    left: 0;
    top: calc(100% + 0.25rem);
    z-index: 10;
    display: grid;
    gap: 0.5rem;
    justify-items: start;
    width: max-content;
    max-width: calc(100vw - 2rem);
    padding: 0.75rem;
    border: 1px solid var(--border);
    border-radius: 6px;
    background: var(--surface);
  }

  .switch {
    display: flex;
    align-items: center;
    gap: 0.4rem;
  }

  .changed {
    margin: -0.25rem 0 0 1.6rem;
    color: var(--muted);
    font-size: 0.85rem;
  }
</style>
