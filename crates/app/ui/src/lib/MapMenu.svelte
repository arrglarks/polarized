<script lang="ts">
  // The header's Map menu (spec #316 §5): the map's name, edited in place,
  // and the shared switch "Import EVE-Scout connections" with when it last
  // changed. Any member renames the map or flips the switch for everyone;
  // Rust retires and restores the imports. Switching it on applies at once;
  // switching it off asks first (rule 10c), and has no undo.
  import { commands, type EveScoutImport, type MapEntry } from "./bindings";
  import { switchAtOnce } from "./atOnce";
  import { clock, useClock } from "./clock.svelte";
  import DisclosureMenu from "./DisclosureMenu.svelte";
  import EditableField from "./EditableField.svelte";
  import { switchText } from "./eveScout";
  import FollowUpQuestion from "./FollowUpQuestion.svelte";
  import { renameWith } from "./mapName";
  import { onMount } from "svelte";

  let {
    map,
    eveScoutImport,
    onError,
  }: {
    /** The active map's entry in the `maps` topic. */
    map: MapEntry;
    /** The active map's switch, `null` until its view has arrived. */
    eveScoutImport: EveScoutImport | null;
    onError: (e: unknown) => void;
  } = $props();

  let saving = $state(false);

  const changed = $derived(eveScoutImport ? switchText(eveScoutImport, clock.now) : null);
  const pushedOn = () => eveScoutImport?.on ?? true;

  onMount(() => useClock());

  /** The checkbox changed: on applies at once, off asks first. */
  async function change(checkbox: HTMLInputElement, ask: () => void) {
    if (!checkbox.checked) {
      // It stays on until the question is answered.
      checkbox.checked = true;
      ask();
      return;
    }
    saving = true;
    await switchAtOnce(checkbox, pushedOn, () => commands.setEveScoutImport(map.map_id, true), onError);
    saving = false;
  }
</script>

<DisclosureMenu>
  {#snippet toggle(attrs)}
    <button {...attrs} class="map-button">Map</button>
  {/snippet}
  {#snippet children()}
    {@const mapId = map.map_id}
    <div class="map-panel" role="region" aria-label="Map {map.name}">
      {#key mapId}
        <EditableField
          label="Map name"
          value={map.name}
          unavailable={map.arrived ? null : "It can be renamed once the map has arrived."}
          onCommit={renameWith((name) => commands.renameMap(mapId, name))}
        />
      {/key}
      <FollowUpQuestion
        message="Switch off EVE-Scout for everyone?"
        detail="Every imported connection leaves the map for all members."
        verb="Switch off for everyone"
        danger
        onConfirm={() => commands.setEveScoutImport(mapId, false)}
      >
        {#snippet control(ask)}
          <label class="switch">
            <input
              type="checkbox"
              checked={pushedOn()}
              disabled={eveScoutImport === null || saving}
              onchange={(e) => change(e.currentTarget, ask)}
            />
            Import EVE-Scout connections
          </label>
        {/snippet}
      </FollowUpQuestion>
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
    width: 20rem;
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
