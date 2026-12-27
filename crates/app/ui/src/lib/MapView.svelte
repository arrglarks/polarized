<script lang="ts">
  // The active map drawn as a graph. Layout is automatic and the same for
  // every member with the same tree direction (#17, #447): nobody can drag
  // systems; pan and zoom are local.
  import {
    Background,
    Controls,
    SvelteFlow,
    type EdgeTypes,
    type NodeTypes,
    type Viewport,
  } from "@xyflow/svelte";
  import "@xyflow/svelte/dist/style.css";
  import { onMount, untrack } from "svelte";
  import { notificationCorner, panelSide, treeDirection } from "./arrangement";
  import {
    commands,
    events,
    type Destinations,
    type EveScoutState,
    type Kills,
    type MapView,
    type Presence,
  } from "./bindings";
  import CentreButton from "./CentreButton.svelte";
  import { clock, useClock } from "./clock.svelte";
  import ConnectionPathLine from "./ConnectionPath.svelte";
  import ConnectionPanel from "./ConnectionPanel.svelte";
  import { cardKey } from "./cardKeys";
  import { destinationsOf, isPrivateDestination } from "./destinations";
  import DestinationsBox from "./DestinationsBox.svelte";
  import { destinationsState } from "./destinationsState.svelte";
  import {
    flowGraph,
    groupNodeId,
    keepMeasured,
    withCharacters,
    withImports,
    withKills,
    withOutline,
    withRemoval,
    withRoute,
    type MapEdge,
    type MapNode,
    type GroupNode,
    type Outline,
    type UnknownNode,
    unknownNodeId,
  } from "./flow";
  import { cardOf, folded, unfoldedHubs } from "./folding";
  import { centreTarget } from "./follow";
  import GroupCard from "./GroupCard.svelte";
  import GroupPathLine from "./GroupPath.svelte";
  import { killsBySystem, warningsOf } from "./kills";
  import KillWarnings from "./KillWarnings.svelte";
  import { unknownKey } from "./layout";
  import { setOpenConnection } from "./openConnection";
  import { OpenPanel, type FocusTarget } from "./openPanel.svelte";
  import { markHandled, shortcutFires } from "./shortcuts";
  import { PickedRoute } from "./pickedRoute.svelte";
  import { routeMarks } from "./routeMarks";
  import { placePresence } from "./presence";
  import type { Committable } from "./sidePanel";
  import PresenceCounts from "./PresenceCounts.svelte";
  import { provideRemovalHost } from "./removal";
  import UndoToast from "./UndoToast.svelte";
  import Notices from "./Notices.svelte";
  import RemovalOffers from "./RemovalOffers.svelte";
  import SignaturePrompts from "./SignaturePrompts.svelte";
  import { CANVAS_ID, canvas, FocusFallback, focusOnceShown } from "./focusFallback";
  import { keepFocusWhenHidden } from "./leavingControl.svelte";
  import { subscribe } from "./topic";
  import SystemNodeCard from "./SystemNode.svelte";
  import SystemPanel from "./SystemPanel.svelte";
  import SystemSearch from "./SystemSearch.svelte";
  import UnknownCard from "./UnknownCard.svelte";
  import UnknownPanel from "./UnknownPanel.svelte";
  import UnknownPathLine from "./UnknownPath.svelte";
  import { expiredKeys, sameKeys } from "./unknown";
  import { FIT_VIEW, keepGrab, PannedView, viewports, type PanSurface } from "./viewports";
  import {
    clampWidth,
    DEFAULT_WIDTH,
    loadWidth,
    MIN_WIDTH,
    saveWidth,
    widenBy,
    widthTo,
  } from "./panelWidth";

  let {
    view,
    eveScout,
    onError,
  }: {
    view: MapView;
    /** How fresh EVE-Scout's feed is here, for an import's Checked row. */
    eveScout: EveScoutState;
    onError: (e: unknown) => void;
  } = $props();

  const nodeTypes: NodeTypes = {
    system: SystemNodeCard,
    unknown: UnknownCard,
    deadEnds: GroupCard,
  };
  const edgeTypes: EdgeTypes = {
    connection: ConnectionPathLine,
    unknown: UnknownPathLine,
    deadEnds: GroupPathLine,
  };

  // Each EVE-Scout hub's dead ends are folded into one card, the same for
  // every member (spec #131 §12.3). The hubs unfolded are this screen's
  // own, like pan and zoom, kept per map while the window is open.
  let foldChanges = $state(0);
  const unfolded = $derived.by(() => {
    void foldChanges;
    return unfoldedHubs.of(view.map_id);
  });
  const fold = $derived(folded(view, unfolded));

  // Unfolding and folding swap a group card for its Fold button and back.
  // Focus on the one that goes moves to the one that comes (rule 21).
  function unfold(hub: number) {
    const hadFocus = holdsFocus(cardElement(groupNodeId(hub)));
    unfoldedHubs.unfold(view.map_id, hub);
    foldChanges++;
    if (hadFocus) focusOnceShown(() => foldButtons[hub]);
  }

  function foldAgain(hub: number, button: HTMLElement) {
    const hadFocus = holdsFocus(button);
    unfoldedHubs.fold(view.map_id, hub);
    foldChanges++;
    if (hadFocus) focusOnceShown(() => cardElement(groupNodeId(hub)));
  }

  /** Each unfolded hub's Fold button. */
  const foldButtons: Record<number, HTMLElement> = $state({});

  function holdsFocus(element: Element | null | undefined): boolean {
    return !!element && element.contains(document.activeElement);
  }

  /** A card on the canvas, by its Svelte Flow node ID. */
  function cardElement(id: string): HTMLElement | null {
    return document.querySelector<HTMLElement>(
      `#${CANVAS_ID} .svelte-flow__node[data-id="${CSS.escape(id)}"]`,
    );
  }

  let centreButton = $state<CentreButton>();

  /**
   * Centres the map on `system`'s card, or the one it is folded into, and
   * rings that. The selected system stays, as pastes go to it (spec #382
   * §8.4).
   */
  function centreOnSystem(system: number) {
    const id = cardOf(fold, system);
    if (id === null) return;
    centreButton?.centreOn(id);
    cardElement(id)?.animate(
      [
        { boxShadow: "0 0 0 3px var(--danger)", borderRadius: "8px" },
        { boxShadow: "0 0 0 14px transparent", borderRadius: "14px" },
      ],
      // Once the pan is nearly there.
      { duration: 900, iterations: 2, delay: 250 },
    );
  }

  // One local 1 s tick drives every countdown on the map.
  onMount(useClock);

  // Which side panel is open. The rules for that are all in `OpenPanel`.
  const openPanel = new OpenPanel({
    view: () => view,
    commit: async () => (await panel?.commit()) ?? true,
    selectSystem: commands.selectSystem,
    claimSignature: commands.claimSignature,
    focusIn() {
      const active = document.activeElement;
      if (active === null || active === document.body) return "nowhere";
      return holdsFocus(panelBox) ? "panel" : "elsewhere";
    },
    moveFocus: (to) => focusOnceShown(() => focusTarget(to)),
    onError: (e) => onError(e),
  });
  const showing = $derived(openPanel.showing);
  const selected = $derived(openPanel.selected);
  // Kept apart from `showing`: a System panel that has just gone may still
  // read its card.
  const card = $derived(openPanel.card);
  /** The panel drawn now. */
  let panel = $state<Committable | null>(null);
  let panelBox = $state<HTMLElement>();

  function focusTarget(to: FocusTarget): HTMLElement | null {
    if (to.kind === "heading") return panelBox?.querySelector<HTMLElement>("aside h2") ?? canvas();
    if (to.kind === "unknown") return cardElement(unknownNodeId(to.unknown));
    return cardElement(String(to.id)) ?? (to.orCanvas ? canvas() : null);
  }

  // The keys of the unknown systems expired by now (spec #100 §2), sorted.
  // Replaced only when the set changes, so the map is laid out again only
  // when one expires, not on every tick.
  let expired = $state.raw<string[]>([]);
  $effect(() => {
    const next = expiredKeys(view.unknowns, clock.now);
    if (!sameKeys(untrack(() => expired), next)) expired = next;
  });
  // Before the DOM update, while a panel about to go still shows whether it
  // holds focus.
  $effect.pre(() => openPanel.viewChanged(expired));

  let nodes = $state.raw<MapNode[]>([]);
  let edges = $state.raw<MapEdge[]>([]);

  // Where your characters and your peers' are. Rust says which are stale;
  // a stale peer's age counts up on the clock's tick.
  let presence = $state.raw<Presence | null>(null);
  onMount(() =>
    subscribe(events.presence, commands.getPresence, (v) => (presence = v), onError),
  );
  const shownPresence = $derived(presence?.map_id === view.map_id ? presence : null);
  const placed = $derived(
    placePresence(
      shownPresence,
      fold.view.systems.map((s) => s.id),
    ),
  );

  // zKillboard's recent kills in the systems the map draws.
  let kills = $state.raw<Kills | null>(null);
  onMount(() => subscribe(events.kills, commands.getKills, (v) => (kills = v), onError));
  const systemKills = $derived(killsBySystem(kills, view.map_id));
  const killWarnings = $derived(warningsOf(kills, view.map_id));

  // How far the systems on the Destinations list are.
  let destinations = $state.raw<Destinations | null>(null);
  onMount(() =>
    subscribe(events.destinations, commands.getDestinations, (v) => (destinations = v), onError),
  );
  const shownDestinations = $derived(destinationsOf(destinations, view.map_id));
  // The picked destination's route: which of its two is shown, and the
  // system pointed at in the ribbon.
  const route = new PickedRoute({
    topic: () => shownDestinations,
    pick: commands.pickDestination,
    onError: (e) => onError(e),
  });

  /** The marks of the route the ribbon shows: none while the box is closed or
   * folded. */
  const marks = $derived(
    routeMarks(
      destinationsState.open && !destinationsState.folded ? route.shown : null,
      route.pointed?.system_id ?? null,
      (system) => cardOf(fold, system),
    ),
  );

  // The connection and far system a hovered signature row outlines.
  let outline = $state<Outline | null>(null);
  // A row that goes with its panel takes its outline along: a removed
  // element hears no blur or mouseleave.
  const openLine = $derived(showing?.kind === "connection" ? showing.line.id : null);
  const cardId = $derived(card?.id ?? null);
  $effect(() => {
    void openLine;
    void cardId;
    outline = null;
  });

  // A connection's label opens it too, wherever on its line it sits.
  setOpenConnection((id) => openPanel.openConnection(id));

  // An Unpin, Remove home or Remove system that takes the system off the
  // view closes its panel; focus then goes to the canvas, not to the page (rule 21).
  const panelFallback = new FocusFallback();
  $effect(() => {
    void card;
    panelFallback.settle();
  });

  // "Add a home" goes when this member may no longer edit homes; "Pin a
  // system" beside it stays.
  let homeTool = $state<HTMLElement>();
  let pinTool = $state<HTMLElement>();
  keepFocusWhenHidden(
    () => view.may_edit_homes,
    () => homeTool,
    () => pinTool?.querySelector("input"),
  );

  const openGhost = $derived(
    showing?.kind === "unknown" ? unknownKey(showing.unknown) : null,
  );

  // The tree direction `nodes` are laid out in. The canvas is rebuilt when
  // it changes, as the cards' handles move to other sides, and fits the map:
  // its viewport has been forgotten.
  let laidDirection = $state(treeDirection.value);

  // Lay the whole map out again on every push, when an unknown system
  // expires, and when the tree direction changes. Reads `view`, `selected`,
  // `openGhost`, `expired` and the direction, writes `nodes` and `edges`, so
  // the writes and the clock are untracked.
  $effect(() => {
    void expired;
    const now = untrack(() => clock.now);
    const direction = treeDirection.value;
    const laid = flowGraph(fold.view, selected, openGhost, now, fold.groups, direction);
    const graph = withImports(laid.nodes, laid.edges, selected);
    untrack(() => {
      const outlined = withOutline(graph.nodes, graph.edges, outline);
      const removed = withRemoval(outlined.nodes, outlined.edges, view.removal);
      const routed = withRoute(removed.nodes, removed.edges, marks);
      const placedNodes = withCharacters(routed.nodes, placed.onCards);
      nodes = keepMeasured(withKills(placedNodes, systemKills), nodes);
      edges = routed.edges;
      laidDirection = direction;
    });
  });

  // Hovering a signature row outlines without laying the map out again.
  $effect(() => {
    const o = outline;
    untrack(() => {
      const outlined = withOutline(nodes, edges, o);
      nodes = outlined.nodes;
      edges = outlined.edges;
    });
  });

  // The picked route is marked without laying the map out again.
  $effect(() => {
    const m = marks;
    untrack(() => {
      const routed = withRoute(nodes, edges, m);
      nodes = routed.nodes;
      edges = routed.edges;
    });
  });

  // Characters move without laying the map out again.
  $effect(() => {
    const onCards = placed.onCards;
    untrack(() => {
      nodes = withCharacters(nodes, onCards);
    });
  });

  // So do kills.
  $effect(() => {
    const bySystem = systemKills;
    untrack(() => {
      nodes = withKills(nodes, bySystem);
    });
  });

  // The side panel's width: the user's choice, clamped so a smaller window
  // still leaves the canvas its room.
  let mapWidth = $state(0);
  let chosenWidth = $state(loadWidth());
  const panelWidth = $derived(
    mapWidth > 0 ? clampWidth(chosenWidth, mapWidth) : chosenWidth,
  );
  /** How far the panel moves the canvas's left edge into the map area. */
  const inset = $derived(panelSide.value === "left" && showing !== null ? panelWidth : 0);

  // This map's pan and zoom from the last time it was shown; with none, the
  // canvas fits the map. The canvas's own viewport makes up for a panel on
  // the left, so no card moves on screen when one opens, closes, is resized
  // or changes side.
  let panned = $state.raw(
    new PannedView(untrack(() => viewports.get(view.map_id)) ?? { x: 0, y: 0, zoom: 1 }),
  );

  // Before the canvas gets the viewport that makes up for the panel.
  let lastInset = untrack(() => inset);
  $effect.pre(() => {
    const surface = document.querySelector(`#${CANVAS_ID} .svelte-flow__zoom`);
    keepGrab(surface as PanSurface | null, inset - lastInset);
    lastInset = inset;
  });

  function setViewport(viewport: Viewport) {
    panned = new PannedView(viewport, inset);
    viewports.remember(view.map_id, panned.at(0));
  }

  // The notifications keep their corner, and what else is over the map makes
  // room: the zoom controls and the "Fold … dead ends" buttons.
  const corner = $derived(notificationCorner.value);
  const controlsCorner = $derived(corner === "bottom-left" ? "bottom-right" : "bottom-left");
  let canvasHeight = $state(0);
  let foldsHeight = $state(0);
  let boxHeight = $state(0);
  let ribbonHeight = $state(0);
  const boxOpen = $derived(destinationsState.open && shownDestinations !== null);
  /** How much wider, in px, the map area is than the box with notifications
   * beside it need: 0 if it is narrower. */
  let spareWidth = $state(0);
  const wide = $derived(spareWidth > 0);
  /** The notifications go below the open box: they have its side, or there
   * isn't the width for both. */
  const stacked = $derived(boxOpen && (!wide || corner === "bottom-left"));
  /** How far down the box and the ribbon beside or below it go, in px. */
  const destinationsHeight = $derived.by(() => {
    if (!boxOpen) return 0;
    return wide ? Math.max(boxHeight, ribbonHeight) : boxHeight + ribbonHeight;
  });
  /** Too low, in px, for notifications in a top corner to end above the zoom
   * controls: they go beside them. */
  const LOW_CANVAS = 400;

  // A drag in progress: the width before it, which Esc puts back.
  let drag = $state<{ before: number; pointer: number } | null>(null);
  const resizing = $derived(drag !== null);

  function setWidth(width: number, save: boolean) {
    chosenWidth = clampWidth(width, mapWidth);
    if (save) saveWidth(chosenWidth);
  }

  function startResize(event: PointerEvent) {
    if (event.button !== 0) return;
    event.preventDefault();
    const handle = event.currentTarget as HTMLElement;
    handle.setPointerCapture(event.pointerId);
    // The handle takes focus, as a control does on press, so it hears Esc.
    handle.focus();
    drag = { before: chosenWidth, pointer: event.pointerId };
  }

  /** Esc during a drag puts the old width back (rule 16). */
  function cancelResize(event: KeyboardEvent) {
    if (!drag) return;
    markHandled(event);
    const handle = event.currentTarget as HTMLElement;
    if (handle.hasPointerCapture(drag.pointer)) handle.releasePointerCapture(drag.pointer);
    chosenWidth = drag.before;
    drag = null;
  }

  function moveResize(event: PointerEvent) {
    if (!resizing) return;
    const mapView = (event.currentTarget as HTMLElement).closest(".map-view");
    if (!mapView) return;
    setWidth(widthTo(panelSide.value, event.clientX, mapView.getBoundingClientRect()), false);
  }

  function endResize() {
    if (!drag) return;
    drag = null;
    saveWidth(chosenWidth);
  }

  function resizeByKey(event: KeyboardEvent) {
    if (event.key === "Escape") return cancelResize(event);
    const by = widenBy(panelSide.value, event.key);
    if (by === 0) return;
    event.preventDefault();
    setWidth(panelWidth + by, true);
  }

  // The cascade removal question attaches to the control that started it,
  // wherever that is (spec #316 §13): it reads the preview from here.
  provideRemovalHost({
    get mapId() {
      return view.map_id;
    },
    get removal() {
      return view.removal;
    },
    get characters() {
      return shownPresence?.characters ?? [];
    },
    nameOf,
    onError: (e) => onError(e),
    panel: () => panelBox?.querySelector<HTMLElement>("aside h2[tabindex]") ?? null,
    card: () => (card ? cardElement(String(card.id)) : null),
  });

  function nameOf(systemId: number): string {
    return view.systems.find((s) => s.id === systemId)?.name ?? String(systemId);
  }

  /** What a click on a card, or Enter or Space on it, does. */
  function openCard(node: MapNode) {
    if (node.type === "deadEnds") unfold((node as GroupNode).data.group.hub);
    else if (node.type === "unknown") openPanel.openUnknown((node as UnknownNode).data.unknown);
    else openPanel.select(Number(node.id));
  }

  /** Closes `node`'s own panel, if it is showing. Whether it was. */
  function closeCard(node: MapNode): boolean {
    if (node.type === "deadEnds") return false;
    return openPanel.closeOwn(
      node.type === "unknown" ? (node as UnknownNode).data.unknown : Number(node.id),
    );
  }

  /**
   * Enter or Space on a focused card does what a click does, and Esc
   * closes its panel (rule 19). Focus stays on the card. Runs while the
   * key heads for the card and stops it there: Svelte Flow's own node keys
   * would only highlight the card, and its Esc blurs it, dropping focus to
   * `body`. An Esc that closes nothing isn't marked handled.
   */
  function cardKeydown(event: KeyboardEvent) {
    const key = cardKey(event);
    const node = key && nodes.find((n) => n.id === key.id);
    if (!key || !node) return;
    event.stopPropagation();
    if (key.action === "open") {
      markHandled(event);
      openCard(node);
    } else if (closeCard(node)) {
      markHandled(event);
    }
  }

  /** Ctrl+V that passes the shortcut filter: a probe scan for the selected system. */
  async function paste(event: ClipboardEvent) {
    if (!shortcutFires(event)) return;
    const text = event.clipboardData?.getData("text/plain") ?? "";
    if (text === "") return;
    event.preventDefault();
    const [map, system] = [view.map_id, selected];
    try {
      // Rust has to know of a click just before this: while a jump is held,
      // only a system clicked since takes the scan at once.
      await openPanel.selectionSettled();
      await commands.pasteScan(map, system, text);
    } catch (e) {
      onError(e);
    }
  }

  async function addHome(systemId: number) {
    try {
      await commands.addHome(view.map_id, systemId);
    } catch (e) {
      onError(e);
    }
  }

  async function pin(systemId: number) {
    try {
      await commands.pinSystem(view.map_id, systemId);
    } catch (e) {
      onError(e);
    }
  }
</script>

<svelte:window onpaste={paste} />

<div
  class="map-view"
  class:with-panel={showing !== null}
  class:panel-left={panelSide.value === "left"}
  bind:clientWidth={mapWidth}
  style:--panel-width="{panelWidth}px"
>
  <div class="toolbar">
    <!-- Above the box it opens, and beside a search: after the counts it
         would take a row of its own in a narrow window with large text. -->
    <button class="destinations-toggle" onclick={() => destinationsState.toggle()}>
      {destinationsState.open ? "Hide destinations" : "Destinations"}
    </button>
    {#if view.may_edit_homes}
      <div class="tool" bind:this={homeTool}>
        <SystemSearch
          label="Add a home"
          onPick={(hit) => addHome(hit.id)}
        />
      </div>
    {/if}
    <div class="tool" bind:this={pinTool}>
      <SystemSearch
        label="Pin a system"
        onPick={(hit) => pin(hit.id)}
      />
    </div>
    <PresenceCounts online={placed.online} offline={placed.offline} />
  </div>

  <!-- Focus lands here from code only, when nowhere nearer is left (rule 21).
       Keys on its focused cards reach it from inside (rule 19). -->
  <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
  <div
    class="canvas"
    id={CANVAS_ID}
    tabindex="-1"
    role="region"
    aria-label="Map"
    bind:clientHeight={canvasHeight}
    style:--destinations-height="{destinationsHeight}px"
    onkeydowncapture={cardKeydown}
  >
    <!-- Over the map area, beside the panel and never over it, with nothing
         over anything else. The stack is one column in the corner picked in
         Settings (#447): the signature prompts, the offers to remove
         signatures a scan didn't contain (#576), the kill warnings, the
         notices, then the undo toast nearest the corner (spec #316 §1.8,
         §14.4), so in a top corner it runs upwards. The Destinations box has
         the top-left corner (#614), and they are in what it leaves. -->
    <div
      class="over-map {corner} controls-{controlsCorner}"
      class:low={canvasHeight < LOW_CANVAS}
      class:beside={boxOpen && !stacked}
      class:stacked
      class:wide
      style:--folds-height="{foldsHeight}px"
    >
      <div class="spare-width" bind:clientWidth={spareWidth}></div>
      <div class="corners">
        {#if boxOpen && shownDestinations}
          <DestinationsBox
            destinations={shownDestinations}
            {route}
            hasCard={(system) => cardOf(fold, system) !== null}
            onCentre={centreOnSystem}
            {onError}
            bind:boxHeight
            bind:ribbonHeight
          />
        {/if}
        <div class="rest">
          <div class="stack">
            <SignaturePrompts mapId={view.map_id} prompts={view.prompts} {nameOf} {onError} />
            <RemovalOffers mapId={view.map_id} systems={view.systems} {onError} />
            <KillWarnings warnings={killWarnings} onCentre={centreOnSystem} {onError} />
            <Notices />
            <UndoToast mapId={view.map_id} {onError} />
          </div>
          <div class="folds" bind:offsetHeight={foldsHeight}>
            {#each fold.unfolded as g (g.hub)}
              <button
                bind:this={foldButtons[g.hub]}
                onclick={(e) => foldAgain(g.hub, e.currentTarget)}
              >
                Fold {nameOf(g.hub)}'s {g.systems.length} dead ends
              </button>
            {/each}
          </div>
        </div>
      </div>
    </div>
    {#if view.systems.length === 0}
      <p class="hint">
        {#if view.may_edit_homes}
          Add a home to start the map, then select a system to connect it to
          others.
        {:else}
          This map has no home yet. Its owner or a manager has to add one.
        {/if}
      </p>
    {:else}
      {#key laidDirection}
        <SvelteFlow
          bind:nodes
          bind:edges
          bind:viewport={() => panned.at(inset), setViewport}
          {nodeTypes}
          {edgeTypes}
          fitView={viewports.get(view.map_id) === undefined}
          fitViewOptions={FIT_VIEW}
          minZoom={0.2}
          nodesDraggable={false}
          nodesConnectable={false}
          elementsSelectable={true}
          deleteKey={null}
          selectionKey={null}
          multiSelectionKey={null}
          proOptions={{ hideAttribution: true }}
          onnodeclick={({ node }) => openCard(node as MapNode)}
          onpaneclick={() => openPanel.select(null)}
          onedgeclick={({ edge }) => {
            if (edge.type === "connection") openPanel.openConnection(edge.id);
          }}
        >
          <Background gap={24} />
          <Controls showLock={false} fitViewOptions={FIT_VIEW} position={controlsCorner}>
            <CentreButton
              target={centreTarget(view.followed, nodes)}
              bind:this={centreButton}
            />
          </Controls>
        </SvelteFlow>
      {/key}
    {/if}
  </div>

  {#if showing}
  <div class="panel" bind:this={panelBox}>
  <!-- A focusable separator is a widget (WAI-ARIA window splitter). -->
  <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
  <div
    class="resize"
    class:dragging={resizing}
    role="separator"
    aria-orientation="vertical"
    aria-label="Resize panel"
    aria-valuemin={MIN_WIDTH}
    aria-valuemax={clampWidth(Infinity, mapWidth)}
    aria-valuenow={panelWidth}
    tabindex="0"
    onpointerdown={startResize}
    onpointermove={moveResize}
    onpointerup={endResize}
    onpointercancel={endResize}
    onkeydown={resizeByKey}
    ondblclick={() => setWidth(DEFAULT_WIDTH, true)}
  ></div>
  {#if showing.kind === "connection"}
    {#key showing.opening}
      <ConnectionPanel
        mapId={view.map_id}
        line={showing.line}
        sizes={view.sizes}
        {eveScout}
        {nameOf}
        onClaim={(system, sigId) => openPanel.claimOnOpen(system, sigId)}
        onSelectSystem={(system) => openPanel.follow(system)}
        onClose={() => openPanel.close()}
        {onError}
        bind:this={panel}
      />
    {/key}
  {:else if showing.kind === "unknown"}
    {#key openGhost}
      <UnknownPanel
        mapId={view.map_id}
        unknown={showing.unknown}
        classes={view.classes}
        sizes={view.sizes}
        systemName={nameOf(showing.unknown.system)}
        onSelectSystem={() => openPanel.select(showing.unknown.system)}
        onClose={() => openPanel.close()}
        {onError}
        bind:this={panel}
      />
    {/key}
  {:else if card}
    {#key card.id}
      <SystemPanel
        mapId={view.map_id}
        {card}
        {view}
        {eveScout}
        kills={systemKills.get(card.id)}
        mayEditHomes={view.may_edit_homes}
        privateDestination={isPrivateDestination(shownDestinations, card.id)}
        onClose={() => openPanel.close()}
        {onError}
        onOutline={(o) => (outline = o)}
        onSelectSystem={(system) => openPanel.follow(system)}
        bind:editing={openPanel.editing}
        bind:this={panel}
        fallback={panelFallback}
      />
    {/key}
  {/if}
  </div>
  {/if}
</div>

<style>
  .map-view {
    display: grid;
    grid-template-columns: 1fr;
    grid-template-rows: auto 1fr;
    height: 100%;
    min-height: 0;
  }

  .map-view.with-panel {
    grid-template-columns: minmax(0, 1fr) var(--panel-width);
  }

  .map-view.with-panel.panel-left {
    grid-template-columns: var(--panel-width) minmax(0, 1fr);
  }

  /* It scrolls only for the hint of an empty map: the flow fills it. */
  .canvas {
    grid-area: 2 / 1;
    position: relative;
    min-height: 0;
    overflow: hidden auto;
  }

  .with-panel.panel-left > .canvas {
    grid-column: 2;
  }

  .panel {
    grid-area: 2 / 2;
    position: relative;
    display: grid;
    grid-template-rows: minmax(0, 1fr);
    grid-template-columns: minmax(0, 1fr);
    min-height: 0;
    container-type: inline-size;
  }

  .panel-left > .panel {
    grid-column: 1;
  }

  /* Whatever the panel, it fits its width: that can be 240px with text at
     200% (#265). Text wraps rather than widen it, and its sides take no
     more room than at 100%. Positioned, so that what is visually hidden in
     it scrolls with it. */
  .panel > :global(aside) {
    position: relative;
    border: 0 solid var(--border);
    border-left-width: 1px;
    grid-template-columns: minmax(0, 1fr);
    padding-inline: min(1rem, 15px);
    overflow-wrap: break-word;
  }

  .panel > :global(aside :is(input, select, textarea)) {
    min-width: 0;
    max-width: 100%;
  }

  /* Narrow for its text, as it never is at 100%: values go under their
     names, fields under each other, a signature's name gets a line of its
     own, and a date, which can't wrap, shrinks to fit. */
  @container (max-width: 14rem) {
    .panel > :global(aside dl) {
      grid-template-columns: minmax(0, 1fr);
    }

    .panel > :global(aside :is(.fields, .class-size)) {
      flex-direction: column;
      align-items: stretch;
    }

    .panel > :global(aside h2) {
      min-width: 0;
      font-size: 0.95rem;
    }

    .panel > :global(aside .staged) {
      padding-inline: 0.15rem;
    }

    .panel > :global(aside :is(.kind, .kind-toggle.named)) {
      gap: 0.2rem;
      font-size: 0.8rem;
    }

    .panel > :global(aside :is(.option, .kind-toggle.named)) {
      padding-inline: 0.2rem;
    }

    .panel > :global(aside .class-size > .class-tag) {
      align-self: start;
    }

    .panel > :global(aside .row > .field > .anchor) {
      flex-basis: 6rem;
    }

    .panel > :global(aside input[type="datetime-local"]) {
      font-size: 5cqi;
    }
  }

  .panel-left > .panel > :global(aside) {
    border-width: 0 1px 0 0;
  }

  /* Straddles the panel's border with the map: drag it, or focus it and use
     the arrow keys. Double-click puts the default width back. */
  .resize {
    position: absolute;
    top: 0;
    bottom: 0;
    left: -3px;
    width: 7px;
    z-index: 10;
    cursor: col-resize;
    touch-action: none;
  }

  .panel-left .resize {
    left: auto;
    right: -3px;
  }

  /* Focused, it shows the ring every control does (spec #316 §1.3). */
  .resize:hover,
  .resize.dragging {
    background: var(--accent);
    opacity: 0.5;
  }

  .toolbar {
    grid-column: 1 / -1;
    display: flex;
    flex-wrap: wrap;
    gap: 0.5rem;
    padding: 0.5rem 1rem;
    border-bottom: 1px solid var(--border);
  }

  .tool {
    flex: 1 1 6rem;
    max-width: 16rem;
  }

  .destinations-toggle {
    align-self: center;
    white-space: nowrap;
  }

  /* The Destinations box in the top-left corner, and in the rest of the map
     area the fold buttons and the notifications. */
  .over-map {
    position: absolute;
    inset: 0;
    /* Over the map, but under an open menu or a search's list, whose options
       it would cover: the Settings panel's own, with large text. */
    z-index: 9;
    container-type: inline-size;
    pointer-events: none;
    /* What the zoom controls take up along each side of their corner:
       Svelte Flow's margin, the buttons and a gap. */
    --controls-width: 49px;
    --controls-height: 134px;
  }

  .spare-width {
    position: absolute;
    width: calc(100% - 40rem);
  }

  .corners {
    display: flex;
    height: 100%;
  }

  /* The Destinations box and the picked route's ribbon, which DestinationsBox
     draws. */
  .corners > :global(.places > *) {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    min-width: 0;
  }

  .corners > :global(.places > .box-place) {
    grid-area: box;
    padding: 10px;
  }

  .corners > :global(.places > .ribbon-place) {
    grid-area: ribbon;
  }

  /* With the notifications in a bottom corner, one at the top and one at the
     bottom. */
  .rest {
    flex: 1;
    min-width: 0;
    height: 100%;
    display: flex;
    flex-direction: column;
    justify-content: space-between;
  }

  /* In a top corner the notifications are beside the fold buttons, or below
     them when there isn't the width for both. */
  :is(.top-left, .top-right) .rest {
    flex-flow: row wrap;
    place-content: flex-start;
    align-items: flex-start;
  }

  .top-left .rest {
    flex-direction: row-reverse;
  }

  .stack {
    position: relative;
    /* Drawn after the fold buttons, though Tab reaches it first. */
    order: 1;
    display: flex;
    flex-direction: column;
    align-items: flex-end;
    /* Taller than the room it has, it scrolls. */
    max-height: calc(100% - var(--folds-height));
    overflow: hidden auto;
    padding: 1rem;
  }

  :is(.top-left, .top-right) .stack {
    /* Beside the fold buttons if what it holds now fits there; with room
       to spare, as wide as a notice gets, with the padding. */
    flex: 1 1 auto;
    max-width: min(100%, 33rem);
    /* Upwards, so what is last is nearest the corner here too. */
    flex-direction: column-reverse;
  }

  :is(.top-left, .bottom-left) .stack {
    align-items: flex-start;
  }

  .top-left .stack {
    margin-right: auto;
  }

  .top-right .stack {
    margin-left: auto;
  }

  /* Clear of the zoom controls: beside them, or, in the corner above them,
     ending higher up if the map area has the height. */
  .controls-bottom-left .stack {
    padding-left: max(1rem, var(--controls-width));
  }

  .controls-bottom-right .stack {
    padding-right: max(1rem, var(--controls-width));
  }

  .top-left:not(.low) .stack {
    padding-left: 1rem;
    max-height: calc(100% - var(--folds-height) - var(--controls-height));
  }

  .stack > :global(*) {
    flex-shrink: 0;
    pointer-events: auto;
  }

  /* The same gap between whichever of them show. Four children are always
     there: the notices' list, kept while empty so its live region is
     ready, takes no gap then; the live regions of the offers, the kill
     warnings and the undo toast are absolutely positioned, so they take
     none either. */
  .stack > :global(*:not(:first-child):not(:empty)) {
    margin-top: 0.5rem;
  }

  :is(.top-left, .top-right) .stack > :global(*:not(:first-child):not(:empty)) {
    margin-block: 0 0.5rem;
  }

  /* "Fold Thera's N dead ends", one per hub unfolded on this screen: top
     right, or top left while the notifications are there. */
  .folds {
    align-self: flex-end;
    max-width: 100%;
    display: grid;
    gap: 4px;
  }

  :is(.top-left, .top-right) .folds {
    align-self: flex-start;
  }

  .folds:not(:empty) {
    padding: 10px 10px 0;
  }

  .low.controls-bottom-left .folds:not(:empty) {
    padding-left: max(10px, var(--controls-width));
  }

  .low.controls-bottom-right .folds:not(:empty) {
    padding-right: max(10px, var(--controls-width));
  }

  .folds > button {
    pointer-events: auto;
  }

  /* The open box beside the others. It ends above the zoom controls, or is
     beside them when the map area is low, and the rest is clear of both. The
     ribbon is at the top of the rest. */
  .beside .corners {
    display: grid;
    grid-template-areas: "box ribbon" "box rest";
    grid-template-columns: auto minmax(0, 1fr);
    grid-template-rows: minmax(0, max-content) minmax(50%, 1fr);
  }

  .beside.low .corners {
    padding-left: var(--controls-width);
  }

  .beside .corners > :global(.places > .box-place) {
    align-self: start;
    max-height: calc(100% - var(--controls-height));
  }

  .beside.low .corners > :global(.places > .box-place) {
    max-height: 100%;
  }

  .wide .corners > :global(.places > .ribbon-place:not(:empty)) {
    padding: 10px 10px 0 0;
  }

  .beside .rest {
    grid-area: rest;
    --controls-width: 0px;
    --controls-height: 0px;
  }

  /* Narrower than a notice can be, rather than below the fold buttons. */
  .beside:is(.top-left, .top-right) .stack {
    flex-basis: 20rem;
  }

  /* The open box above the others: the box, the ribbon, the notifications,
     then the fold buttons, or the notifications last, against the bottom, if
     that is their corner. The box and the notifications share the height,
     each scrolling in its part. If even the least of each doesn't fit, all
     of it scrolls. */
  .stacked .corners {
    display: grid;
    grid-template-areas: "box" "ribbon" "stack" "folds";
    grid-template-columns: minmax(0, 1fr);
    grid-template-rows:
      minmax(auto, max-content) max-content minmax(auto, max-content)
      max-content;
    align-content: start;
    overflow: hidden auto;
  }

  .stacked:is(.bottom-left, .bottom-right) .corners {
    grid-template-areas: "box" "ribbon" "folds" "." "stack";
    grid-template-rows:
      minmax(auto, max-content) max-content max-content minmax(0, 1fr)
      minmax(auto, max-content);
  }

  /* As wide as this only with the notifications bottom left: they are below
     the box, and the others beside it. */
  .stacked.wide .corners {
    grid-template-areas: "box ribbon" "box folds" "box ." "stack stack";
    grid-template-columns: auto minmax(0, 1fr);
    grid-template-rows: max-content max-content minmax(0, 1fr) fit-content(50%);
  }

  .stacked .rest {
    display: contents;
    /* They have a row of their own. */
    --folds-height: 0px;
  }

  /* What stays, and a line, which has two rows in large text, or two lines.
     The rest is the padding and the border. */
  .stacked .corners > :global(.places > .box-place:not(.folded)) {
    min-height: calc(var(--head-height) + min(var(--body-height), 3.6rem) + 22px);
  }

  .stacked.wide .corners > :global(.places > .box-place) {
    align-self: start;
    max-height: 100%;
  }

  .stacked:not(.wide) .corners > :global(.places > .ribbon-place:not(:empty)) {
    padding: 0 10px 10px;
  }

  .stacked .folds {
    grid-area: folds;
    place-self: start;
  }

  .stacked:not(.wide) .folds:not(:empty) {
    padding-block: 0 10px;
  }

  .stacked.wide .folds {
    justify-self: end;
  }

  .stacked .stack {
    grid-area: stack;
    min-height: 3rem;
    max-width: none;
    margin-inline: 0;
    padding-block: 0 10px;
  }

  /* With nothing in it, it leaves its room to the others. */
  .stacked .stack:not(:has(> :global(:not(:empty, .visually-hidden)))) {
    min-height: 0;
    padding-block: 0;
  }

  /* Above the zoom controls, but for notifications in the corner beside
     them, or all beside them when the map area is low. */
  .stacked:is(.top-left, .top-right):not(.low) .corners {
    padding-bottom: var(--controls-height);
  }

  .stacked:is(.bottom-left, .bottom-right):not(.low) .stack {
    min-height: var(--controls-height);
  }

  /* So they are at the bottom of that room, and can still be scrolled to. */
  :is(.bottom-left, .bottom-right) .stack::before {
    content: "";
    margin-top: auto;
  }

  .stacked.low.controls-bottom-left .corners {
    padding-left: var(--controls-width);
  }

  .stacked.low.controls-bottom-right .corners {
    padding-right: var(--controls-width);
  }

  .stacked:is(.low, .top-left, .top-right) .rest {
    --controls-width: 0px;
    --controls-height: 0px;
  }

  .hint {
    padding: 1rem;
    /* Below the Destinations box, which would hide it. */
    margin-top: max(1em, var(--destinations-height));
    color: var(--muted);
  }

  /* Cards, lines and their labels already scale with zoom, so text size
     doesn't: sizes in here are in px, or in em of this one. */
  .canvas :global(.svelte-flow) {
    font-size: 15px;
    --xy-background-color: var(--bg);
    --xy-edge-stroke: var(--muted);
    --xy-edge-stroke-width: 2;
  }

  /* The app's button padding would squash the control icons. */
  .canvas :global(.svelte-flow__controls-button) {
    padding: 4px;
    border-radius: 0;
  }

  .canvas :global(.svelte-flow__edge.collapsed path) {
    opacity: 0.35;
    stroke-dasharray: 3 5;
  }

  /* A line in a life state with a colour is drawn in it, selected or not.
     Svelte Flow's own rules read these, so a line without one keeps their
     stroke. */
  .canvas :global(.svelte-flow__edge-path) {
    --xy-edge-stroke: var(--life-colour, var(--muted));
    --xy-edge-stroke-selected: var(--life-colour, var(--xy-edge-stroke-selected-default));
  }

  .canvas :global(.svelte-flow__edge-path.life-expired) {
    stroke-dasharray: 2 4;
  }

  .canvas :global(.svelte-flow__edge-path.mass-reduced) {
    stroke-width: 3;
  }

  .canvas :global(.svelte-flow__edge-path.mass-critical) {
    stroke-width: 4;
  }

  .canvas :global(.svelte-flow__edge) {
    cursor: pointer;
  }

  /* EVE-Scout's imports (spec #131 §12.2): drawn in its blue, unless their
     life state has a colour, and dimmed with the systems on the map only
     through them. Each lights up on hover, next to the selected system or on
     the picked route. Hubs are never dimmed. */
  .canvas :global(.svelte-flow__edge.imported .svelte-flow__edge-path) {
    --xy-edge-stroke: var(--life-colour, var(--es));
  }

  .canvas :global(.svelte-flow__edge.imported:not(.near-selected, .on-route)),
  .canvas :global(.connection-label.imported:not(.near-selected)) {
    opacity: 0.3;
  }

  .canvas :global(.svelte-flow__node.import-only:not(.selected, .near-selected, .on-route)) {
    opacity: 0.45;
  }

  /* Its card dims itself, all but its kills (spec #382 §7.2). */
  .canvas :global(.svelte-flow__node-deadEnds:not(.near-selected, .on-route, :hover)) {
    --dim: 0.45;
  }

  .canvas :global(.svelte-flow__edge-deadEnds:not(.near-selected, .on-route)) {
    opacity: 0.3;
  }

  .canvas :global(.svelte-flow__edge.imported:hover),
  .canvas :global(.svelte-flow__edge.imported:has(.lit)),
  .canvas :global(.connection-label.imported:hover),
  .canvas :global(.svelte-flow__node.import-only:hover) {
    opacity: 1;
  }

  /* The line to a hub's folded dead ends: thick, in EVE-Scout's blue, and
     not clickable. */
  .canvas :global(.svelte-flow__edge-path.group-line) {
    --xy-edge-stroke: var(--es);
    stroke-width: 6;
    opacity: 0.5;
  }

  .canvas :global(.svelte-flow__edge-deadEnds) {
    cursor: default;
    pointer-events: none;
  }

  /* The picked route (spec #614, B7): dashes that move the way it goes, and
     a dashed ring outside the selected card's solid one. A hovered signature
     row's line is a solid accent one, and a line a removal would take stays
     red. */
  .canvas
    :global(.svelte-flow__edge.on-route:not(.outlined, .removing) .svelte-flow__edge-path) {
    stroke: var(--accent);
    stroke-width: 5;
    stroke-dasharray: 11 6;
    opacity: 1;
  }

  @media (prefers-reduced-motion: no-preference) {
    .canvas
      :global(.svelte-flow__edge.on-route:not(.outlined, .removing) .svelte-flow__edge-path) {
      animation: route-dashes 0.8s linear infinite var(--route-way, normal);
    }
  }

  .canvas :global(.svelte-flow__edge.backwards) {
    --route-way: reverse;
  }

  @keyframes -global-route-dashes {
    to {
      stroke-dashoffset: -17;
    }
  }

  .canvas :global(.svelte-flow__node.on-route)::before {
    content: "";
    position: absolute;
    inset: -7px;
    border: 2px dashed var(--accent);
    border-radius: 11px;
    pointer-events: none;
  }

  /* The one pointed at in the ribbon. */
  .canvas :global(.svelte-flow__node.on-route.pointed)::before {
    border: 3px solid var(--text);
  }

  /* A hovered signature row's connection and far system. */
  .canvas :global(.svelte-flow__edge.outlined .svelte-flow__edge-path) {
    stroke: var(--accent);
    stroke-width: 4;
  }

  .canvas :global(.svelte-flow__node.outlined) {
    outline: 2px solid var(--accent);
    outline-offset: 3px;
    border-radius: 8px;
  }

  /* A previewed cascade removal: what it takes is struck out in red, and
     a pin it leaves alone gets a dotted outline (#84 §6). */
  .canvas :global(.svelte-flow__node.removing) {
    opacity: 0.55;
    outline: 2px dashed var(--danger);
    outline-offset: 3px;
    border-radius: 8px;
  }

  .canvas :global(.svelte-flow__node.removing .name) {
    text-decoration: line-through;
  }

  .canvas :global(.svelte-flow__node.lone-pin) {
    outline: 2px dotted var(--muted);
    outline-offset: 3px;
    border-radius: 8px;
  }

  .canvas :global(.svelte-flow__edge.removing .svelte-flow__edge-path) {
    stroke: var(--danger);
    stroke-dasharray: 6 4;
  }

  /* The line to an unknown system: drawn like a connection but dashed, and
     not clickable. */
  .canvas :global(.svelte-flow__edge-path.unknown-line) {
    stroke-dasharray: 2 4;
    opacity: 0.6;
  }

  .canvas :global(.svelte-flow__edge-unknown) {
    cursor: default;
    pointer-events: none;
  }

  .canvas :global(.svelte-flow__edge.cross-link path) {
    stroke-dasharray: 8 4;
  }

  .canvas :global(.svelte-flow__edge-label) {
    font-size: 10px;
    color: var(--muted);
    background: var(--bg);
    padding: 0 3px;
    border-radius: 3px;
  }

  /* Svelte Flow sets `pointer-events: all` on a label inline. A connection's
     label opens the connection itself and lights its line on hover
     (`opens`), as it needn't be over its line (#255). A label on a line to
     an unknown system, which a click doesn't open, lets clicks through. */
  .canvas :global(.connection-label) {
    pointer-events: none !important;
    color: var(--life-colour, var(--muted));
    font-weight: var(--life-weight, normal);
  }

  .canvas :global(.connection-label.opens) {
    pointer-events: all !important;
    cursor: pointer;
  }

  .canvas :global(.connection-label.life-collapsed) {
    opacity: 0.5;
  }

  /* One of the line's sigs is claimed for another connection too (spec
     #100 §9): its label carries a warning until someone fixes it. */
  .canvas :global(.connection-label.conflict) {
    color: var(--danger);
    font-weight: 600;
  }
</style>
