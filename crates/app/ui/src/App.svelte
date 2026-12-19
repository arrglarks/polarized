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
  import { canvas, FocusFallback, type Focusable } from "./lib/focusFallback";
  import JoinDialog from "./lib/JoinDialog.svelte";
  import MapMenu from "./lib/MapMenu.svelte";
  import MapSwitcher from "./lib/MapSwitcher.svelte";
  import MapView from "./lib/MapView.svelte";
  import Notices from "./lib/Notices.svelte";
  import { listenForNotices, notices } from "./lib/noticeList.svelte";
  import PeersMenu from "./lib/PeersMenu.svelte";
  import { torHelp, torText, waitingTroubleText } from "./lib/sharing";
  import { subscribe } from "./lib/topic";

  let installation = $state.raw<Installation | null>(null);
  let maps = $state.raw<Maps | null>(null);
  let mapView = $state.raw<ActiveMapView | null>(null);
  let characters = $state.raw<Characters | null>(null);
  let dialog = $state<"create" | "join" | null>(null);
  /** The button that opened the dialog: focus goes back to it (rule 21). */
  let opener = $state.raw<HTMLElement | null>(null);
  let emptyState: HTMLElement | undefined = $state();
  let header: HTMLElement | undefined = $state();

  // The empty state goes when the first map arrives, as after a join from
  // it, whose dialog put focus back on its "Join a map…". Focus then goes
  // to the canvas, or the main area while the map hasn't arrived (rule 21).
  const focusFallback = new FocusFallback();
  const mainArea: Focusable = {
    get isConnected() {
      return canvas() !== null;
    },
    focus: () => canvas()?.focus(),
  };
  $effect.pre(() => {
    void maps;
    if (emptyState?.isConnected) focusFallback.leaving(emptyState, { openerContainer: mainArea });
    // The header goes with the last map, as after leaving it from the
    // Peers menu, whose toggle then had focus.
    else if (header?.isConnected) focusFallback.leaving(header, { openerContainer: mainArea });
  });
  $effect(() => {
    void maps;
    focusFallback.settle();
  });

  const activeMap = $derived(maps?.maps.find((m) => m.active) ?? null);
  /** Whether the map view shows: as the template below decides. */
  const mapShown = $derived(
    installation !== null &&
      !!maps?.maps.length &&
      !(activeMap && !activeMap.arrived) &&
      !!mapView?.map,
  );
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
      listenForNotices(),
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

  function openDialog(kind: NonNullable<typeof dialog>, event: MouseEvent) {
    opener = event.currentTarget as HTMLElement;
    dialog = kind;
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
    <main class="empty" tabindex="-1" bind:this={emptyState}>
      <h1>No maps yet</h1>
      <p>
        A map holds the systems and wormholes you and your group find. Create
        one to start mapping.
      </p>
      <div class="empty-actions">
        <button class="primary" onclick={(e) => openDialog("create", e)}>
          Create a map…
        </button>
        <button onclick={(e) => openDialog("join", e)}>Join a map…</button>
      </div>
      <p class="empty-tor">{@render tor()}</p>
    </main>
  {:else}
    <header bind:this={header}>
      <MapSwitcher maps={maps.maps} onSwitch={switchTo} />
      {#if activeMap}
        <MapMenu
          map={activeMap}
          {eveScoutImport}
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
        />
      {/if}
      <span class="spacer"></span>
      {@render tor()}
      <CharactersMenu onError={failed} />
      <button onclick={(e) => openDialog("join", e)}>Join a map…</button>
      <button onclick={(e) => openDialog("create", e)}>Create a map…</button>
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
  <JoinDialog {opener} onClose={() => (dialog = null)} />
{:else if dialog === "create"}
  <CreateMapDialog {opener} onClose={() => (dialog = null)} />
{/if}

<!-- With a map showing, its map area draws the notices between the
     signature prompts and the undo toast, beside the panel (spec #316 §1.8,
     §14.4). -->
{#if !mapShown}
  <div class="window-notices">
    <Notices />
  </div>
{/if}

<style>
  .window-notices {
    position: fixed;
    right: 1rem;
    bottom: 1rem;
    left: 1rem;
    display: flex;
    justify-content: flex-end;
    pointer-events: none;
  }

  .window-notices > :global(*) {
    pointer-events: auto;
  }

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
