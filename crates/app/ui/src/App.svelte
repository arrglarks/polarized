<script lang="ts">
  import { onMount } from "svelte";
  import {
    commands,
    events,
    type ActiveMapView,
    type Characters,
    type Installation,
    type MapId,
    type Maps,
  } from "./lib/bindings";
  import CharactersMenu from "./lib/CharactersMenu.svelte";
  import CreateMapDialog from "./lib/CreateMapDialog.svelte";
  import EveScoutChip from "./lib/EveScoutChip.svelte";
  import { clock, useClock } from "./lib/clock.svelte";
  import { errorMessage } from "./lib/errors";
  import JoinDialog from "./lib/JoinDialog.svelte";
  import LeaveDialog from "./lib/LeaveDialog.svelte";
  import MapMenu from "./lib/MapMenu.svelte";
  import MapNameDialog from "./lib/MapNameDialog.svelte";
  import MapSwitcher from "./lib/MapSwitcher.svelte";
  import MapView from "./lib/MapView.svelte";
  import Notices from "./lib/Notices.svelte";
  import PeersMenu from "./lib/PeersMenu.svelte";
  import UndoToast from "./lib/UndoToast.svelte";
  import { torHelp, torText, waitingTroubleText } from "./lib/sharing";
  import { subscribe } from "./lib/topic";

  let installation = $state.raw<Installation | null>(null);
  let maps = $state.raw<Maps | null>(null);
  let mapView = $state.raw<ActiveMapView | null>(null);
  let characters = $state.raw<Characters | null>(null);
  let dialog = $state<"create" | "rename" | "join" | "leave" | null>(null);
  let notices: Notices;

  const activeMap = $derived(maps?.maps.find((m) => m.active) ?? null);
  /** The active map's EVE-Scout switch, once its view has arrived. */
  const eveScoutImport = $derived(
    mapView?.map && mapView.map.map_id === activeMap?.map_id
      ? mapView.map.eve_scout_import
      : null,
  );
  const waitingTrouble = $derived(
    activeMap
      ? waitingTroubleText(activeMap, characters?.gated_maps_without_character ?? [])
      : null,
  );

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
      // Whether a gated map has no character switched on.
      subscribe(
        events.characters,
        commands.getCharacters,
        (v) => (characters = v),
        failed,
      ),
      // Tor's retry countdown and the EVE-Scout chip's age.
      useClock(),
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

{#snippet tor()}
  {#if installation}
    <span class="tor" data-kind={installation.tor.kind} title={torHelp(installation.tor)}>
      {torText(installation.tor, clock.now)}
    </span>
  {/if}
{/snippet}

<div class="shell">
  {#if maps === null || installation === null}
    <main class="empty" aria-busy="true" tabindex="-1"></main>
  {:else if maps.maps.length === 0}
    <main class="empty" tabindex="-1">
      <h1>No maps yet</h1>
      <p>
        A map holds the systems and wormholes you and your group find. Create
        one to start mapping.
      </p>
      <div class="empty-actions">
        <button class="primary" onclick={() => (dialog = "create")}>
          Create a map…
        </button>
        <button onclick={() => (dialog = "join")}>Join a map…</button>
      </div>
      <p class="empty-tor">{@render tor()}</p>
    </main>
  {:else}
    <header>
      <MapSwitcher maps={maps.maps} onSwitch={switchTo} />
      {#if activeMap}
        <MapMenu
          map={activeMap}
          {eveScoutImport}
          onRename={() => (dialog = "rename")}
          onError={failed}
        />
      {/if}
      <EveScoutChip
        feed={installation.eve_scout}
        importOn={eveScoutImport?.on ?? true}
        onError={failed}
      />
      {#if activeMap}
        <PeersMenu
          map={activeMap}
          onError={failed}
          onInfo={(message) => notices.show(message, true)}
          onLeave={() => (dialog = "leave")}
        />
      {/if}
      <span class="spacer"></span>
      {@render tor()}
      <CharactersMenu onError={failed} />
      <button onclick={() => (dialog = "join")}>Join a map…</button>
      <button onclick={() => (dialog = "create")}>Create a map…</button>
    </header>
    <main class="map" tabindex="-1">
      {#if activeMap && !activeMap.arrived}
        <div class="waiting" role="status">
          <h1>Waiting for “{activeMap.name}” to arrive</h1>
          <p>
            The map arrives with the first sync with a member of it, as soon
            as one is online and Tor is connected. It can't be edited until
            then.
          </p>
          {#if waitingTrouble}
            <p class="refusal">{waitingTrouble}</p>
          {/if}
        </div>
      {:else if mapView?.map}
        {#key mapView.map.map_id}
          <MapView
            view={mapView.map}
            eveScout={installation.eve_scout.state}
            onError={failed}
          />
        {/key}
      {/if}
    </main>
  {/if}
</div>

{#if dialog === "join"}
  <JoinDialog onClose={() => (dialog = null)} />
{:else if dialog === "leave" && activeMap}
  <LeaveDialog map={activeMap} onClose={() => (dialog = null)} />
{:else if dialog === "create"}
  <CreateMapDialog onClose={() => (dialog = null)} />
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
<UndoToast activeMap={installation?.active_map ?? null} onError={(m) => notices.show(m)} />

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

  .empty-actions {
    display: flex;
    gap: 0.5rem;
  }

  .tor {
    font-size: 0.85rem;
    color: var(--muted);
    white-space: nowrap;
  }

  .tor[data-kind="Ready"] {
    color: var(--accent);
  }

  .tor[data-kind="Failed"] {
    color: var(--danger);
  }

  .waiting {
    display: grid;
    place-content: center;
    justify-items: center;
    text-align: center;
    height: 100%;
    padding: 1rem;
  }

  .waiting p {
    max-width: 30rem;
    color: var(--muted);
  }

  .waiting .refusal {
    color: var(--danger);
  }

</style>
