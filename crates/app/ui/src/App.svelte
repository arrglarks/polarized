<script lang="ts">
  import { onMount } from "svelte";
  import {
    commands,
    events,
    type ActiveMapView,
    type Installation,
    type MapId,
    type Maps,
  } from "./lib/bindings";
  import CharactersMenu from "./lib/CharactersMenu.svelte";
  import { errorMessage } from "./lib/errors";
  import MapNameDialog from "./lib/MapNameDialog.svelte";
  import MapSwitcher from "./lib/MapSwitcher.svelte";
  import MapView from "./lib/MapView.svelte";
  import Notices from "./lib/Notices.svelte";
  import SettingsDialog from "./lib/SettingsDialog.svelte";
  import { subscribe } from "./lib/topic";

  let installation = $state.raw<Installation | null>(null);
  let maps = $state.raw<Maps | null>(null);
  let mapView = $state.raw<ActiveMapView | null>(null);
  let dialog = $state<"create" | "rename" | "settings" | null>(null);
  let notices: Notices;

  const activeMap = $derived(maps?.maps.find((m) => m.active) ?? null);

  onMount(() => {
    const stops = [
      subscribe(
        events.installation,
        commands.getInstallation,
        (v) => (installation = v),
        failed,
      ),
      subscribe(events.maps, commands.getMaps, (v) => (maps = v), failed),
      subscribe(
        events.activeMapView,
        commands.getActiveMapView,
        (v) => (mapView = v),
        failed,
      ),
    ];
    return () => stops.forEach((stop) => stop());
  });

  function failed(e: unknown) {
    notices.show(errorMessage(e));
  }

  async function switchTo(mapId: MapId) {
    try {
      await commands.setActiveMap(mapId);
    } catch (e) {
      failed(e);
    }
  }
</script>

<div class="shell">
  {#if maps === null || installation === null}
    <main class="empty" aria-busy="true"></main>
  {:else if maps.maps.length === 0}
    <main class="empty">
      <h1>No maps yet</h1>
      <p>
        A map holds the systems and wormholes you and your group find. Create
        one to start mapping.
      </p>
      <button class="primary" onclick={() => (dialog = "create")}>
        Create a map
      </button>
    </main>
  {:else}
    <header>
      <MapSwitcher maps={maps.maps} onSwitch={switchTo} />
      <button onclick={() => (dialog = "rename")} disabled={!activeMap}>
        Rename
      </button>
      <span class="spacer"></span>
      <CharactersMenu onError={failed} />
      <button onclick={() => (dialog = "settings")}>Settings</button>
      <button onclick={() => (dialog = "create")}>New map</button>
    </header>
    <main class="map">
      {#if mapView?.map}
        {#key mapView.map.map_id}
          <MapView view={mapView.map} onError={failed} />
        {/key}
      {/if}
    </main>
  {/if}
</div>

{#if dialog === "create"}
  <MapNameDialog
    title="Create a map"
    submitLabel="Create"
    onSubmit={(name) => commands.createMap(name)}
    onClose={() => (dialog = null)}
  />
{:else if dialog === "settings" && installation}
  <SettingsDialog
    eolThresholdMinutes={installation.eol_threshold_minutes}
    onClose={() => (dialog = null)}
  />
{:else if dialog === "rename" && activeMap}
  {@const mapId = activeMap.map_id}
  <MapNameDialog
    title="Rename map"
    submitLabel="Rename"
    initial={activeMap.name}
    onSubmit={(name) => commands.renameMap(mapId, name)}
    onClose={() => (dialog = null)}
  />
{/if}

<Notices bind:this={notices} />

<style>
  .shell {
    display: grid;
    grid-template-rows: auto 1fr;
    height: 100%;
  }

  header {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    padding: 0.5rem 1rem;
    border-bottom: 1px solid var(--border);
    background: var(--surface);
  }

  .spacer {
    flex: 1;
  }

  main {
    padding: 1rem;
  }

  main.map {
    padding: 0;
    min-height: 0;
  }

  .empty {
    grid-row: 1 / -1;
    display: grid;
    place-content: center;
    justify-items: center;
    text-align: center;
    gap: 0.25rem;
  }

  .empty p {
    max-width: 28rem;
    color: var(--muted);
  }

</style>
