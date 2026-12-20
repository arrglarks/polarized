<script lang="ts">
  // The active map drawn as a graph. Layout is automatic and the same for
  // every member (#17): nobody can drag systems; pan and zoom are local.
  import {
    Background,
    Controls,
    SvelteFlow,
    type EdgeTypes,
    type NodeTypes,
  } from "@xyflow/svelte";
  import "@xyflow/svelte/dist/style.css";
  import { onMount, untrack } from "svelte";
  import {
    commands,
    events,
    type ConnectionLine,
    type EveScoutState,
    type MapView,
    type Presence,
  } from "./bindings";
  import CentreButton from "./CentreButton.svelte";
  import { clock, useClock } from "./clock.svelte";
  import ConnectionPathLine from "./ConnectionPath.svelte";
  import ConnectionPanel from "./ConnectionPanel.svelte";
  import { cardKey } from "./cardKeys";
  import {
    flowGraph,
    groupNodeId,
    keepMeasured,
    withCharacters,
    withImports,
    withOutline,
    withRemoval,
    type MapEdge,
    type MapNode,
    type GroupNode,
    type Outline,
    type UnknownNode,
    unknownNodeId,
  } from "./flow";
  import { folded, unfoldedHubs } from "./folding";
  import { centreTarget } from "./follow";
  import GroupCard from "./GroupCard.svelte";
  import GroupPathLine from "./GroupPath.svelte";
  import { unknownKey } from "./layout";
  import { setOpenConnection } from "./openConnection";
  import { openAfterSwitch, stillOpen, type Replacement } from "./openPanel";
  import { markHandled, shortcutFires } from "./shortcuts";
  import { placePresence } from "./presence";
  import { Selection } from "./selection.svelte";
  import { shownSystem, type Committable } from "./sidePanel";
  import PresenceCounts from "./PresenceCounts.svelte";
  import { provideRemovalHost } from "./removal";
  import UndoToast from "./UndoToast.svelte";
  import Notices from "./Notices.svelte";
  import SignaturePrompts from "./SignaturePrompts.svelte";
  import { CANVAS_ID, canvas, FocusFallback, focusOnceShown } from "./focusFallback";
  import { subscribe } from "./topic";
  import SystemNodeCard from "./SystemNode.svelte";
  import SystemPanel from "./SystemPanel.svelte";
  import SystemSearch from "./SystemSearch.svelte";
  import UnknownCard from "./UnknownCard.svelte";
  import UnknownPanel from "./UnknownPanel.svelte";
  import UnknownPathLine from "./UnknownPath.svelte";
  import { expiredKeys, sameKeys } from "./unknown";
  import { FIT_VIEW, viewports } from "./viewports";
  import {
    clampWidth,
    DEFAULT_WIDTH,
    KEY_STEP,
    loadWidth,
    MIN_WIDTH,
    saveWidth,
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

  // This map's pan and zoom from the last time it was shown, if any. Read
  // once per map: the canvas is rebuilt when the map changes.
  const savedViewport = $derived(viewports.get(view.map_id));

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

  // One local 1 s tick drives every countdown on the map.
  onMount(useClock);

  // The connection whose panel is open. Local: only systems are selected
  // in Rust, since only they take pastes.
  let openConnection = $state<string | null>(null);
  // Set while its founding signature is switched, which replaces the
  // connection (#397): its panel shows `line` until the new one is here.
  let replacement = $state.raw<(Replacement & { line: ConnectionLine }) | null>(null);
  const connectionLine = $derived(
    view.connections.find((c) => c.id === openConnection) ??
      (replacement?.from === openConnection ? replacement?.line : null) ??
      null,
  );
  // Counts the panels opened. A panel that follows its connection to the
  // one replacing it stays the same panel, so it keeps its focus.
  let connectionPanels = $state(0);

  // The unknown system whose panel is open, by `unknownKey`. Local too: it
  // doesn't change the selected system, so pastes still go to its parent.
  let openUnknown = $state<string | null>(null);

  // The keys of the unknown systems expired by now (spec #100 §2), sorted.
  // Replaced only when the set changes, so the map is laid out again only
  // when one expires, not on every tick.
  let expired = $state.raw<string[]>([]);
  $effect(() => {
    const next = expiredKeys(view.unknowns, clock.now);
    if (!sameKeys(untrack(() => expired), next)) expired = next;
  });
  // An open unknown system's panel closes once it expires.
  const unknown = $derived(
    view.unknowns.find(
      (u) => unknownKey(u) === openUnknown && !expired.includes(unknownKey(u)),
    ) ?? null,
  );

  // A panel closes for good once its item leaves the view: removed,
  // claimed or expired. If undo or a peer brings it back, its panel stays
  // closed until it's opened again (#297). Writes only to clear, so each
  // effect settles after one more run.
  $effect(() => {
    const kept = openAfterSwitch(
      openConnection,
      view.connections.map((c) => c.id),
      replacement,
    );
    if (kept !== openConnection) openConnection = kept;
  });
  $effect(() => {
    const kept = stillOpen(
      openUnknown,
      view.unknowns.map(unknownKey).filter((key) => !expired.includes(key)),
    );
    if (kept !== openUnknown) openUnknown = kept;
  });
  // When a claim (or expiry) takes the open unknown system away, its panel
  // goes, maybe with focus in it: focus goes to the card of the system
  // its signature is in, or else the canvas (spec #316 §19.3). Before the
  // DOM update, while the panel still shows whether it holds focus.
  let shownUnknown: number | null = null;
  $effect.pre(() => {
    const was = shownUnknown;
    shownUnknown = unknown?.system ?? null;
    if (unknown !== null || was === null || untrack(() => openUnknown) === null) return;
    if (!holdsFocus(panelBox)) return;
    focusOnceShown(() => cardElement(String(was)) ?? canvas());
  });

  const selection = new Selection(() => view);
  const selected = $derived(selection.current);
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

  // The connection and far system a hovered signature row outlines.
  let outline = $state<Outline | null>(null);
  // A row that goes with its panel takes its outline along: a removed
  // element hears no blur or mouseleave.
  $effect(() => {
    void openConnection;
    void shown;
    outline = null;
  });

  /** Opens a connection's panel once a field being edited in the open one
   * has committed. Focus stays where it is (rule 34). */
  async function openConnectionPanel(id: string) {
    if (!(await panelSettled())) return;
    openUnknown = null;
    if (id !== openConnection) connectionPanels++;
    openConnection = id;
  }

  /** Claims `sigId` for the open connection's end in `systemId`. On its
   * founding side that replaces the connection, and its panel follows. */
  async function claimOnOpen(systemId: number, sigId: string | null) {
    const line = connectionLine;
    if (line === null) return;
    const asked = { from: line.id, to: null, line };
    replacement = asked;
    let to: string | null = null;
    try {
      to = await commands.claimSignature(view.map_id, line.id, systemId, sigId);
    } finally {
      // A later pick has its own.
      if (replacement === asked) replacement = to === null ? null : { ...asked, to };
    }
  }

  /** The open System panel's heading, else the canvas: where focus goes
   * when a Connection panel gives way to it (rule 34). */
  function panelHeading(): HTMLElement | null {
    return panelBox?.querySelector<HTMLElement>("aside h2") ?? canvas();
  }

  /** "In X" in a Connection panel: selects X, focus on its panel's heading
   * (rule 34). */
  async function followConnection(systemId: number) {
    const moveFocus = panelHoldsFocus();
    if (!(await select(systemId)) || !moveFocus) return;
    focusOnceShown(panelHeading);
  }
  // A connection's label opens it too, wherever on its line it sits.
  setOpenConnection(openConnectionPanel);

  // The open side panel, and whether a field in the System panel is being
  // edited. A field being edited commits before its panel closes or swaps
  // (rule 5), and a jump's swap waits for it (rule 6).
  let panel = $state<Committable | null>(null);
  let panelEditing = $state(false);
  let panelBox = $state<HTMLElement>();

  // The system whose panel shows: the selected one, held while a field in
  // its panel is being edited.
  // svelte-ignore state_referenced_locally
  let shown = $state<number | null>(view.selected);
  $effect(() => {
    const next = shownSystem({
      shown: untrack(() => shown),
      selected,
      editing: panelEditing,
      present: view.systems.map((s) => s.id),
    });
    if (next !== untrack(() => shown)) shown = next;
  });

  const selectedCard = $derived(
    view.systems.find((s) => s.id === shown) ?? null,
  );
  // An Unpin or Remove home that takes the system off the view closes its
  // panel; focus then goes to the canvas, not to the page (rule 21).
  const panelFallback = new FocusFallback();
  $effect(() => {
    void selectedCard;
    panelFallback.settle();
  });

  /** Commits a field being edited in the open panel. Whether the panel may
   * close or swap: a failed commit keeps it, with what you typed. */
  async function panelSettled(): Promise<boolean> {
    return (await panel?.commit()) ?? true;
  }

  /** Whether focus is in the side panel, or has fallen to `body` (as a
   * pointer press on a button in WebKit leaves it), so closing the panel
   * should move it on (rule 21). */
  function panelHoldsFocus(): boolean {
    const active = document.activeElement;
    return active === null || active === document.body || holdsFocus(panelBox);
  }

  // Lay the whole map out again on every push, and when an unknown system
  // expires. Reads `view`, `selected`, `openUnknown` and `expired`, writes
  // `nodes` and `edges`, so the writes and the clock are untracked.
  $effect(() => {
    void expired;
    const now = untrack(() => clock.now);
    const laid = flowGraph(
      fold.view,
      selected,
      unknown ? openUnknown : null,
      now,
      fold.groups,
    );
    const graph = withImports(laid.nodes, laid.edges, selected);
    untrack(() => {
      const outlined = withOutline(graph.nodes, graph.edges, outline);
      const marked = withRemoval(outlined.nodes, outlined.edges, view.removal);
      nodes = keepMeasured(withCharacters(marked.nodes, placed.onCards), nodes);
      edges = marked.edges;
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

  // Characters move without laying the map out again.
  $effect(() => {
    const onCards = placed.onCards;
    untrack(() => {
      nodes = withCharacters(nodes, onCards);
    });
  });

  const hasPanel = $derived(
    selectedCard !== null || connectionLine !== null || unknown !== null,
  );

  // The side panel's width: the user's choice, clamped so a smaller window
  // still leaves the canvas its room.
  let mapWidth = $state(0);
  let chosenWidth = $state(loadWidth());
  const panelWidth = $derived(
    mapWidth > 0 ? clampWidth(chosenWidth, mapWidth) : chosenWidth,
  );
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
    setWidth(mapView.getBoundingClientRect().right - event.clientX, false);
  }

  function endResize() {
    if (!drag) return;
    drag = null;
    saveWidth(chosenWidth);
  }

  function resizeByKey(event: KeyboardEvent) {
    if (event.key === "Escape") return cancelResize(event);
    const by =
      event.key === "ArrowLeft" ? KEY_STEP : event.key === "ArrowRight" ? -KEY_STEP : 0;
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
    card: () => (shown === null ? null : cardElement(String(shown))),
  });

  function nameOf(systemId: number): string {
    return view.systems.find((s) => s.id === systemId)?.name ?? String(systemId);
  }

  /** Selects a system, or none, once a field being edited in the open
   * panel has committed. Whether it did. */
  async function select(systemId: number | null): Promise<boolean> {
    if (!(await panelSettled())) return false;
    openConnection = null;
    openUnknown = null;
    shown = systemId;
    // Read now: the command may be sent only after an earlier one's answer.
    const mapId = view.map_id;
    try {
      await selection.pick(systemId, () => commands.selectSystem(mapId, systemId));
    } catch (e) {
      onError(e);
    }
    return true;
  }

  /** What a click on a card, or Enter or Space on it, does. */
  async function openCard(node: MapNode) {
    if (node.type === "deadEnds") {
      unfold((node as GroupNode).data.group.hub);
    } else if (node.type === "unknown") {
      if (!(await panelSettled())) return;
      openConnection = null;
      openUnknown = unknownKey((node as UnknownNode).data.unknown);
    } else {
      select(Number(node.id));
    }
  }

  /** The System panel's × or Esc: deselects, and focus goes to its card. */
  async function closeSystemPanel() {
    const id = shown;
    const moveFocus = panelHoldsFocus();
    if (!(await select(null)) || id === null || !moveFocus) return;
    focusOnceShown(() => cardElement(String(id)));
  }

  /** The Connection panel's × or Esc: its system's panel comes back, with
   * the selection kept, and focus goes to its heading, or else to the
   * canvas (rule 34). */
  async function closeConnectionPanel() {
    const moveFocus = panelHoldsFocus();
    if (!(await panelSettled())) return;
    openConnection = null;
    if (moveFocus) focusOnceShown(panelHeading);
  }

  /** The Unknown panel's × or Esc: focus goes to its ghost card. */
  async function closeUnknownPanel() {
    const ghost = unknown && unknownNodeId(unknown);
    const moveFocus = panelHoldsFocus();
    if (!(await panelSettled())) return;
    openUnknown = null;
    if (ghost && moveFocus) focusOnceShown(() => cardElement(ghost));
  }

  /** Closes `node`'s own panel, if it is open. Whether it was. */
  function closeCard(node: MapNode): boolean {
    if (node.type === "unknown") {
      if (openUnknown !== unknownKey((node as UnknownNode).data.unknown)) return false;
      closeUnknownPanel();
      return true;
    }
    if (node.type !== "system" || Number(node.id) !== shown) return false;
    if (selectedCard === null || connectionLine !== null || unknown !== null) return false;
    closeSystemPanel();
    return true;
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
    try {
      await commands.pasteScan(view.map_id, selected, text);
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
  class:with-panel={hasPanel}
  bind:clientWidth={mapWidth}
  style:--panel-width="{panelWidth}px"
>
  <div class="toolbar">
    <div class="tool">
      <SystemSearch
        label="Add a home"
        onPick={(hit) => addHome(hit.id)}
      />
    </div>
    <div class="tool">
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
    onkeydowncapture={cardKeydown}
  >
    <!-- At the bottom of the map area, beside the panel and never over
         it, one column with none over another: the signature prompts, the
         notices, then the undo toast nearest the corner (spec #316 §1.8,
         §14.4). -->
    <div class="bottom-stack">
      <SignaturePrompts mapId={view.map_id} prompts={view.prompts} {nameOf} {onError} />
      <Notices />
      <UndoToast mapId={view.map_id} {onError} />
    </div>
    {#if fold.unfolded.length > 0}
      <div class="folds">
        {#each fold.unfolded as g (g.hub)}
          <button
            bind:this={foldButtons[g.hub]}
            onclick={(e) => foldAgain(g.hub, e.currentTarget)}
          >
            Fold {nameOf(g.hub)}'s {g.systems.length} dead ends
          </button>
        {/each}
      </div>
    {/if}
    {#if view.systems.length === 0}
      <p class="hint">
        Add a home to start the map, then select a system to connect it to
        others.
      </p>
    {:else}
      {#key view.map_id}
        <SvelteFlow
          bind:nodes
          bind:edges
          {nodeTypes}
          {edgeTypes}
          fitView={savedViewport === undefined}
          fitViewOptions={FIT_VIEW}
          initialViewport={savedViewport}
          onmoveend={(_, viewport) => viewports.remember(view.map_id, viewport)}
          minZoom={0.2}
          nodesDraggable={false}
          nodesConnectable={false}
          elementsSelectable={true}
          deleteKey={null}
          selectionKey={null}
          multiSelectionKey={null}
          proOptions={{ hideAttribution: true }}
          onnodeclick={({ node }) => openCard(node as MapNode)}
          onpaneclick={() => select(null)}
          onedgeclick={({ edge }) => {
            if (edge.type === "connection") openConnectionPanel(edge.id);
          }}
        >
          <Background gap={24} />
          <Controls showLock={false} fitViewOptions={FIT_VIEW}>
            <CentreButton target={centreTarget(view.followed, nodes)} />
          </Controls>
        </SvelteFlow>
      {/key}
    {/if}
  </div>

  {#if hasPanel}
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
  {#if connectionLine}
    {#key connectionPanels}
      <ConnectionPanel
        mapId={view.map_id}
        line={connectionLine}
        sizes={view.sizes}
        {eveScout}
        {nameOf}
        onClaim={claimOnOpen}
        onSelectSystem={followConnection}
        onClose={closeConnectionPanel}
        {onError}
        bind:this={panel}
      />
    {/key}
  {:else if unknown}
    {#key openUnknown}
      <UnknownPanel
        mapId={view.map_id}
        {unknown}
        classes={view.classes}
        sizes={view.sizes}
        systemName={nameOf(unknown.system)}
        onSelectSystem={() => select(unknown.system)}
        onClose={closeUnknownPanel}
        {onError}
        bind:this={panel}
      />
    {/key}
  {:else if selectedCard}
    {#key selectedCard.id}
      <SystemPanel
        mapId={view.map_id}
        card={selectedCard}
        onClose={closeSystemPanel}
        {onError}
        onOutline={(o) => (outline = o)}
        bind:editing={panelEditing}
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

  .panel {
    position: relative;
    display: grid;
    grid-template-rows: minmax(0, 1fr);
    grid-template-columns: minmax(0, 1fr);
    min-height: 0;
    container-type: inline-size;
  }

  /* Whatever the panel, it fits its width: that can be 240px with text at
     200% (#265). Text wraps rather than widen it, and its sides take no
     more room than at 100%. Positioned, so that what is visually hidden in
     it scrolls with it. */
  .panel > :global(aside) {
    position: relative;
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

  /* Straddles the panel's left border: drag it, or focus it and use the
     arrow keys. Double-click puts the default width back. */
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
    flex: 1 1 8rem;
    max-width: 16rem;
  }

  /* It scrolls only for the hint of an empty map: the flow fills it. */
  .canvas {
    position: relative;
    min-height: 0;
    overflow: hidden auto;
  }

  .bottom-stack {
    position: absolute;
    right: 0;
    bottom: 0;
    left: 0;
    z-index: 20;
    display: flex;
    flex-direction: column;
    align-items: flex-end;
    /* Taller than the map area, it scrolls. */
    max-height: 100%;
    overflow: hidden auto;
    padding: 1rem;
    pointer-events: none;
  }

  .bottom-stack > :global(*) {
    flex-shrink: 0;
    pointer-events: auto;
  }

  /* The same gap between whichever of them show. Two children are always
     there: the notices' list, kept while empty so its live region is
     ready, takes no gap then; the undo toast's live region is absolutely
     positioned, so it takes none either. Both rules weigh the same, so the
     :empty one must stay last. */
  .bottom-stack > :global(*:not(:first-child)) {
    margin-top: 0.5rem;
  }

  .bottom-stack > :global(:empty) {
    margin-top: 0;
  }

  /* "Fold Thera's N dead ends", one per hub unfolded on this screen. */
  .folds {
    position: absolute;
    top: 10px;
    right: 10px;
    z-index: 5;
    display: grid;
    gap: 4px;
  }

  .hint {
    padding: 1rem;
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
     through them. Each lights up on hover or next to the selected system.
     Hubs are never dimmed. */
  .canvas :global(.svelte-flow__edge.imported .svelte-flow__edge-path) {
    --xy-edge-stroke: var(--life-colour, var(--es));
  }

  .canvas :global(.svelte-flow__edge.imported:not(.near-selected)),
  .canvas :global(.connection-label.imported:not(.near-selected)) {
    opacity: 0.3;
  }

  .canvas :global(.svelte-flow__node.import-only:not(.selected):not(.near-selected)),
  .canvas :global(.svelte-flow__node-deadEnds:not(.near-selected)) {
    opacity: 0.45;
  }

  .canvas :global(.svelte-flow__edge-deadEnds:not(.near-selected)) {
    opacity: 0.3;
  }

  .canvas :global(.svelte-flow__edge.imported:hover),
  .canvas :global(.svelte-flow__edge.imported:has(.lit)),
  .canvas :global(.connection-label.imported:hover),
  .canvas :global(.svelte-flow__node.import-only:hover),
  .canvas :global(.svelte-flow__node-deadEnds:hover) {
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
