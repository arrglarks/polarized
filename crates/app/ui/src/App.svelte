<script lang="ts">
  import { onMount } from "svelte";
  import {
    commands,
    events,
    type ActiveMapView,
    type Characters,
    type Installation,
    type Maps,
  } from "./lib/bindings";
  import { notificationCorner } from "./lib/arrangement";
  import AboutDialog from "./lib/AboutDialog.svelte";
  import CharactersMenu from "./lib/CharactersMenu.svelte";
  import CreateMapDialog from "./lib/CreateMapDialog.svelte";
  import { errorMessage } from "./lib/errors";
  import { canvas, FocusFallback, type Focusable } from "./lib/focusFallback";
  import JoinDialog from "./lib/JoinDialog.svelte";
  import MapMenu from "./lib/MapMenu.svelte";
  import MapSwitcher from "./lib/MapSwitcher.svelte";
  import MapView from "./lib/MapView.svelte";
  import Notices from "./lib/Notices.svelte";
  import { listenForNotices, notices } from "./lib/noticeList.svelte";
  import NetworkMenu from "./lib/NetworkMenu.svelte";
  import SettingsMenu from "./lib/SettingsMenu.svelte";
  import { waitingTroubleText } from "./lib/sharing";
  import { subscribe } from "./lib/topic";
  import { webPictures } from "./lib/webPictures";

  let installation = $state.raw<Installation | null>(null);
  let maps = $state.raw<Maps | null>(null);
  let mapView = $state.raw<ActiveMapView | null>(null);
  let characters = $state.raw<Characters | null>(null);
  let dialog = $state<"create" | "join" | "about" | null>(null);
  /** The button that opened the dialog: focus goes back to it (rule 21). */
  let opener = $state.raw<HTMLElement | null>(null);
  let emptyState: HTMLElement | undefined = $state();
  let mapControls: HTMLElement | undefined = $state();
  let barHeight = $state(0);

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
    // The Map menu goes with the last map, as after leaving it from there,
    // when its toggle has focus.
    else if (mapControls?.isConnected) {
      focusFallback.leaving(mapControls, { openerContainer: mainArea });
    }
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
  /** The active map's view, once it has arrived: its shared switches. */
  const activeView = $derived(
    mapView?.map && mapView.map.map_id === activeMap?.map_id ? mapView.map : null,
  );
  const eveScoutImport = $derived(activeView?.eve_scout_import ?? null);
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
        (v) => {
          installation = v;
          notices.announce(v.updates.new_version);
          notices.tellOfLogs(v.eve_logs.notice);
        },
        failed,
      ),
      subscribe(
        events.maps,
        commands.getMaps,
        (v) => {
          maps = v;
          webPictures.keepOnly(v.maps.map((m) => m.map_id));
        },
        failed,
      ),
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
        (v) => {
          characters = v;
          notices.needCharacter(v.gated_maps_without_character);
        },
        failed,
      ),
    ];
    return () => stops.forEach((stop) => stop());
  });

  function failed(e: unknown) {
    notices.show(errorMessage(e));
  }

  function openDialog(kind: NonNullable<typeof dialog>, from: HTMLElement) {
    opener = from;
    dialog = kind;
  }
</script>

<div class="shell">
  {#if maps === null || installation === null}
    <main class="empty" aria-busy="true" tabindex="-1"></main>
  {:else}
    <header bind:offsetHeight={barHeight}>
      {#if maps.maps.length > 0}
        <div class="map-controls" bind:this={mapControls}>
          <MapSwitcher
            maps={maps.maps}
            onSwitch={(mapId) => commands.setActiveMap(mapId)}
            onError={failed}
          />
          {#if activeMap}
            <MapMenu
              map={activeMap}
              {eveScoutImport}
              removeExpired={activeView?.remove_expired ?? null}
              onError={failed}
              onInfo={(message) => notices.show(message, true)}
              onOpenDialog={openDialog}
            />
          {/if}
        </div>
      {/if}
      <div class="end">
        <CharactersMenu onError={failed} />
        <NetworkMenu
          tor={installation.tor}
          map={activeMap}
          feed={installation.eve_scout}
          {eveScoutImport}
          onError={failed}
        />
        <SettingsMenu
          updateCheck={installation.updates.check}
          routes={installation.routes}
          kills={installation.kills}
          eveLogs={installation.eve_logs}
          onError={failed}
          onOpenAbout={(from) => openDialog("about", from)}
        />
      </div>
    </header>
    {#if maps.maps.length === 0}
      <main class="empty" tabindex="-1" bind:this={emptyState}>
        <h1>No maps yet</h1>
        <p>
          A map holds the systems and wormholes you and your group find. Create
          one to start mapping.
        </p>
        <div class="empty-actions">
          <button class="primary" onclick={(e) => openDialog("create", e.currentTarget)}>
            Create a map…
          </button>
          <button onclick={(e) => openDialog("join", e.currentTarget)}>Join a map…</button>
        </div>
      </main>
    {:else}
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
  {/if}
</div>

{#if dialog === "join"}
  <JoinDialog {opener} onClose={() => (dialog = null)} />
{:else if dialog === "create"}
  <CreateMapDialog {opener} onClose={() => (dialog = null)} />
{:else if dialog === "about"}
  <AboutDialog {opener} onClose={() => (dialog = null)} />
{/if}

<!-- With a map showing, its map area draws the notices between the
     signature prompts and the undo toast, beside the panel (spec #316 §1.8,
     §14.4). Without one they are in the same corner of the window (#447). -->
{#if !mapShown}
  <div class="window-notices {notificationCorner.value}" style:--bar-height="{barHeight}px">
    <Notices />
  </div>
{/if}

<style>
  .window-notices {
    position: fixed;
    right: 0;
    bottom: 0;
    left: 0;
    display: flex;
    justify-content: flex-end;
    max-height: 100%;
    overflow-y: auto;
    padding: 1rem;
    pointer-events: none;
  }

  .window-notices:is(.top-left, .bottom-left) {
    justify-content: flex-start;
  }

  /* Below the top bar. */
  .window-notices:is(.top-left, .top-right) {
    top: var(--bar-height);
    bottom: auto;
    max-height: calc(100% - var(--bar-height));
  }

  .window-notices > :global(*) {
    pointer-events: auto;
  }

  .shell {
    display: grid;
    grid-template-rows: auto minmax(0, 1fr);
    grid-template-columns: minmax(0, 1fr);
    height: 100%;
  }

  /* Short of room, the map switcher shrinks first, then the bar wraps. Its
     spacing doesn't grow with the text, which leaves two rows enough. */
  header {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: min(0.5rem, 7.5px);
    padding: min(0.5rem, 7.5px) min(1rem, 15px);
    /* WebKitGTK counts the switcher's whole name, past what it shows, and
       would let the page scroll to it. */
    overflow-x: clip;
    border-bottom: 1px solid var(--border);
    background: var(--surface);
  }

  /* Laid out by the bar itself. */
  .map-controls {
    display: contents;
  }

  /* At the bar's far end, and wrapped together. */
  .end {
    display: flex;
    gap: min(0.5rem, 7.5px);
    margin-left: auto;
  }

  main {
    padding: 1rem;
  }

  main.map {
    padding: 0;
    min-height: 0;
  }

  .empty {
    display: grid;
    /* Centred, but never past the top edge when taller than the window. */
    place-content: safe center;
    overflow-y: auto;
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
    flex-wrap: wrap;
    justify-content: center;
    gap: 0.5rem;
  }

  .waiting {
    display: grid;
    place-content: safe center;
    overflow-y: auto;
    overflow-wrap: anywhere;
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
