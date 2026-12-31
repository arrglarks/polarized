<script lang="ts">
  // The active map drawn as a graph. Layout is automatic: nobody can drag
  // systems; pan and zoom are local, and an update keeps one card where it is
  // on screen (#688 D42). The tree is the same for every member with the same
  // tree direction (#17, #447), the web isn't (#688).
  import {
    Background,
    Controls,
    SvelteFlow,
    type EdgeTypes,
    type NodeTypes,
    type Viewport,
  } from "@xyflow/svelte";
  import "@xyflow/svelte/dist/style.css";
  import { onDestroy, onMount, tick, untrack } from "svelte";
  import { mapLayout, notificationCorner, panelSide, treeDirection } from "./arrangement";
  import {
    commands,
    events,
    type Destinations,
    type EveScoutState,
    type Kills,
    type MapView,
    type Presence,
    type UnknownSystem,
  } from "./bindings";
  import CentreButton from "./CentreButton.svelte";
  import { autoCentre, Centring } from "./centring.svelte";
  import { clock, useClock } from "./clock.svelte";
  import ConnectionPathLine from "./ConnectionPath.svelte";
  import ConnectionPanel from "./ConnectionPanel.svelte";
  import { cardKey } from "./cardKeys";
  import { destinationsOf, isPrivateDestination } from "./destinations";
  import DestinationsBox from "./DestinationsBox.svelte";
  import { destinationsState } from "./destinationsState.svelte";
  import {
    drawnMap,
    flowGraph,
    keepMeasured,
    withCharacters,
    withImports,
    withKept,
    withKills,
    withLeaving,
    withMarks,
    withOutline,
    withRemoval,
    withRoute,
    type MapEdge,
    type MapNode,
    type GroupNode,
    type Outline,
    type UnknownNode,
    type UnknownPath,
  } from "./flow";
  import { cardOf, folded, unfoldedHubs } from "./folding";
  import { centreButton, centreTarget } from "./follow";
  import GroupCard from "./GroupCard.svelte";
  import GroupPathLine from "./GroupPath.svelte";
  import KeptChains from "./KeptChains.svelte";
  import { killsBySystem, warningsOf } from "./kills";
  import KillWarnings from "./KillWarnings.svelte";
  import MapCorners from "./MapCorners.svelte";
  import MapMessage from "./MapMessage.svelte";
  import { setOpenLine } from "./openLine";
  import { OpenPanel, type FocusTarget } from "./openPanel.svelte";
  import { markHandled, shortcutFires } from "./shortcuts";
  import { PickedRoute } from "./pickedRoute.svelte";
  import { groupCardId, unknownKey, type Picture } from "./picture";
  import { routeMarks } from "./routeMarks";
  import { MARKED } from "./motion";
  import { placeCards, Playback, setPlayback } from "./playback.svelte";
  import { placePresence } from "./presence";
  import type { Committable } from "./sidePanel";
  import PresenceCounts from "./PresenceCounts.svelte";
  import { provideRemovalHost } from "./removal";
  import UndoToast from "./UndoToast.svelte";
  import { notices } from "./noticeList.svelte";
  import Notices from "./Notices.svelte";
  import RemovalOffers from "./RemovalOffers.svelte";
  import SignaturePrompts from "./SignaturePrompts.svelte";
  import { CANVAS_ID, canvas, FocusFallback, focusOnceShown } from "./focusFallback";
  import { keepFocusWhenHidden } from "./leavingControl.svelte";
  import { subscribe } from "./topic";
  import { treePicture } from "./tree";
  import SystemNodeCard from "./SystemNode.svelte";
  import SystemPanel from "./SystemPanel.svelte";
  import TidyUpButton from "./TidyUpButton.svelte";
  import SystemSearch from "./SystemSearch.svelte";
  import UnknownCard from "./UnknownCard.svelte";
  import UnknownPathLine from "./UnknownPath.svelte";
  import { expiredKeys, sameKeys, withoutExpired } from "./unknown";
  import { centredOn, FIT_VIEW, held, inHand, keepGrab, PannedView, viewports, type PanSurface } from "./viewports";
  import type { Picture as WebPicture } from "./web/web";
  import { WebDrawing } from "./webDrawing.svelte";
  import { WebLines, setWebLines } from "./webLines.svelte";
  import { labelTextWidth, labelWidthsOf, stillShown, webMapOf, type MapAndFolds } from "./webMap";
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

  // The keys of the unknown systems expired by now (spec #100 §2), sorted.
  // Replaced only when the set changes, so the map is laid out again only
  // when one expires, not on every tick.
  let expired = $state.raw<string[]>([]);
  $effect(() => {
    const next = expiredKeys(view.unknowns, clock.now);
    if (!sameKeys(untrack(() => expired), next)) expired = next;
  });

  // Each EVE-Scout hub's dead ends are folded into one card, the same for
  // every member (spec #131 §12.3). The hubs unfolded are this screen's
  // own, like pan and zoom, kept per map while the window is open.
  let foldChanges = $state(0);

  /** The map as it is now. The clock is untracked: `expired` says when it matters. */
  const newest: MapAndFolds = $derived.by(() => {
    void expired;
    void foldChanges;
    return {
      view: withoutExpired(view, untrack(() => clock.now)),
      unfolded: unfoldedHubs.of(view.map_id),
    };
  });

  // The web is worked out in a worker, each update from the picture before.
  // Until that is ready the old picture stays (#688 D28), and once the member
  // has picked the web, the tree does (D56). A map it can't draw shows as a
  // tree, which has everything on it.
  const web = new WebDrawing(untrack(() => view.map_id), {
    onError: (e) => onError(e),
    onTidyUp: (before) => void tidiedUp(before),
  });
  onDestroy(() => web.stop());
  const showsWeb = $derived(mapLayout.value === "web" && !web.showsTree);
  let waitedForWeb = false;
  $effect(() => {
    if (mapLayout.value !== "web") {
      return untrack(() => {
        web.stop();
        // Picked again before the web showed: the tree is as it was, and so
        // is its view, which picking a layout has forgotten.
        if (waitedForWeb) viewports.remember(view.map_id, panned.at(0));
        waitedForWeb = false;
      });
    }
    waitedForWeb = !showsWeb;
    const map = newest;
    untrack(() => {
      const drawn = drawnMap(folded(map.view, map.unfolded));
      web.draw(webMapOf(map), labelWidthsOf(drawn, clock.now, labelTextWidth), map);
    });
  });

  /** Undoes the last tidy up, until the undo toast takes it. */
  let undoTidyUp: (() => void) | null = null;

  /** The web was tidied up, and `before` was the picture until then; with
   * `null` nothing better was found. */
  async function tidiedUp(before: WebPicture | null) {
    if (before === null) return notices.show("The map is already as tidy as it gets", true);
    undoTidyUp = () => web.undoTidyUp(before);
    try {
      // Rust answers with the notice that opens the toast.
      await commands.tidiedUp(view.map_id);
    } catch (e) {
      onError(e);
    }
  }

  function takeTidyUp() {
    const undo = undoTidyUp;
    undoTidyUp = null;
    return undo;
  }

  /** The map as it shows: with the web, what comes and goes waits for the picture. */
  const shown = $derived(showsWeb ? stillShown(web.map, newest) : newest);
  const fold = $derived(folded(shown.view, shown.unfolded));

  function unfold(hub: number) {
    unfoldedHubs.unfold(view.map_id, hub);
    foldChanges++;
  }

  function foldAgain(hub: number) {
    unfoldedHubs.fold(view.map_id, hub);
    foldChanges++;
  }

  /** Each unfolded hub's Fold button. */
  const foldButtons: Record<number, HTMLElement> = $state({});

  // Unfolding and folding swap a group card for its Fold button and back.
  // Focus on the one that goes moves to the one that comes (rule 21): before
  // the DOM update, while the one that goes can still hold it.
  let foldedBefore = untrack(() => fold.groups);
  $effect.pre(() => {
    const [was, now] = [foldedBefore, fold.groups];
    foldedBefore = now;
    untrack(() => {
      for (const { hub } of was) {
        if (!now.some((g) => g.hub === hub) && holdsFocus(cardElement(groupCardId(hub)))) {
          focusOnceShown(() => foldButtons[hub]);
        }
      }
      for (const { hub } of now) {
        if (!was.some((g) => g.hub === hub) && holdsFocus(foldButtons[hub])) {
          focusOnceShown(() => cardElement(groupCardId(hub)));
        }
      }
    });
  });

  /** The canvas is about to be rebuilt, which can be long after the member
   * picked the web: focus in it stays on its card or its control, or else
   * goes to the canvas (rule 21). */
  function keepFocusOnCanvas() {
    const focused = document.activeElement;
    if (!focused?.closest(`#${CANVAS_ID} .svelte-flow`)) return;
    const id = focused.closest<HTMLElement>(".svelte-flow__node")?.dataset.id;
    const control = focused.closest(".svelte-flow__controls-button")?.className ?? null;
    focusOnceShown(() => (id !== undefined ? cardElement(id) : control !== null ? controlElement(control) : null) ?? canvas());
  }

  function holdsFocus(element: Element | null | undefined): boolean {
    return !!element && element.contains(document.activeElement);
  }

  /** A card on the canvas, by its ID: none for one that is only fading. */
  function cardElement(id: string): HTMLElement | null {
    return document.querySelector<HTMLElement>(
      `#${CANVAS_ID} .svelte-flow__node[data-id="${CSS.escape(id)}"]:not(.leaving)`,
    );
  }

  /** One of the map's corner controls, by its classes: a label can change. */
  function controlElement(className: string): HTMLElement | null {
    return document.querySelector<HTMLElement>(`#${CANVAS_ID} [class="${CSS.escape(className)}"]`);
  }

  /**
   * Centres the map on `system`'s card, or the one it is folded into, and
   * rings that. The selected system stays, as pastes go to it (spec #382
   * §8.4).
   */
  function centreOnSystem(system: number) {
    const id = cardOf(fold, system);
    if (id === null) return;
    centring.centreOn(id);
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
    openRow: (sigId) => void tick().then(() => panel?.openRow?.(sigId)),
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
    // The card can still be waiting for the web's next picture.
    const waits = showsWeb && !(to.id in picture.cards);
    return cardElement(String(to.id)) ?? (waits ? canvas() : null);
  }

  // Before the DOM update, while a panel about to go still shows whether it
  // holds focus.
  $effect.pre(() => openPanel.viewChanged());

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

  /** A click on a line or its label. One that has left the map, and waits for
   * the web's next picture to go, opens nothing. One to a hub's folded dead
   * ends counts as a click beside it. The tree's lets clicks through. */
  function clickLine(id: string) {
    const edge = edges.find((e) => e.id === id);
    if (edge?.type === "unknown") openUnknown((edge as UnknownPath).data!.unknown);
    else if (edge?.type !== "connection") openPanel.select(null);
    else if (view.connections.some((c) => c.id === id)) openPanel.openConnection(id);
  }

  // A label opens what its line does, wherever on the line it sits.
  setOpenLine(clickLine);

  /** What a click on an unknown system or its line does: nothing if it has
   * left the map, and waits for the web's next picture to go. */
  function openUnknown(unknown: UnknownSystem) {
    const still = newest.view.unknowns.some((u) => unknownKey(u) === unknownKey(unknown));
    if (still) openPanel.openUnknown(unknown);
  }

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

  /** The unknown system whose row is open in the System panel, by
   * `unknownKey`: its card is highlighted. */
  let openGhost = $state<string | null>(null);

  // What the map draws, and the layout's picture of it. Worked out again on
  // every push, when a hub is folded or unfolded and when an unknown system
  // expires, and the picture when the tree direction changes too.
  const drawn = $derived(drawnMap(fold));
  const NOTHING: Picture = { cards: {}, lines: [] };
  const picture: Picture = $derived(
    showsWeb ? (web.picture ?? NOTHING) : treePicture(drawn, treeDirection.value),
  );

  // How `nodes` are laid out: as the web, or as a tree in this direction. When
  // it changes, the canvas is rebuilt and fits the map. So it does when the map
  // opens and its web is drawn from scratch (#688 D33).
  const arrangement = $derived(showsWeb ? "web" : treeDirection.value);
  let laidOut = untrack(() => arrangement);
  let lastPicture = untrack(() => picture);
  let canvases = $state(0);

  // Plays each update as one movement (#688 section 7). The first drawing
  // and a change of layout play nothing (D26, D33). The view moves
  // along with one card (D42), and that never counts as a move of the user's.
  const playback = new Playback({
    looking: () => ({
      selected,
      middle: panned.middle(canvasSize(), inset),
    }),
    inHand: () => inHand(panSurface()),
    move(by, left) {
      panned = panned.movedBy(by);
      rememberView(panned.movedBy(left));
    },
  });
  setPlayback(playback);
  setWebLines(
    new WebLines({ shown: () => showsWeb, edges: () => edges, moving: () => playback.moving?.lines ?? null }),
  );
  onDestroy(() => playback.stop());

  // Draw the whole map again when it, its picture or the selection changes.
  // Writes `nodes` and `edges`, which the marks below then update alone, so
  // the marks are untracked here.
  $effect(() => {
    const arranged = arrangement;
    const graph = flowGraph(drawn, picture, selected, openGhost);
    const kept = withKept(graph.nodes, graph.edges, shown.view.kept_chains);
    const near = withImports(kept.nodes, kept.edges, selected);
    const scene = { map: shown.view, picture };
    untrack(() => {
      // Without a pan and zoom from before, the canvas fits the map by itself.
      const opensAnew =
        showsWeb && web.drawnAnew && picture !== lastPicture && viewports.get(view.map_id) !== undefined;
      lastPicture = picture;
      const rebuilds = arranged !== laidOut || opensAnew;
      if (rebuilds) {
        fitting = true;
        viewports.forget(view.map_id);
        keepFocusOnCanvas();
        canvases++;
      }
      if (picture === NOTHING) playback.clear();
      else if (rebuilds) playback.show(scene);
      else playback.update(scene);
      const outlined = withOutline(near.nodes, near.edges, outline);
      const removed = withRemoval(outlined.nodes, outlined.edges, view.removal);
      const routed = withRoute(removed.nodes, removed.edges, marks);
      const placedNodes = withCharacters(routed.nodes, placed.onCards);
      const next = withKills(placedNodes, systemKills);
      // A rebuilt canvas measures its cards itself. Given their old sizes it
      // would find nothing changed, and never draw their lines.
      const sized = rebuilds ? next : keepMeasured(next, nodes);
      const marked = withMarks(sized, routed.edges, playback.marked);
      ({ nodes, edges } = withLeaving(marked.nodes, marked.edges, { nodes, edges }, playback.moving));
      laidOut = arranged;
    });
  });

  // Centres the map on a card: by a click, or by itself with auto-centre on
  // (#730). While it pans, no update moves the view along with a card.
  let centreControl = $state<CentreButton>();
  /** Whether the canvas has yet to fit the map, as one without a pan and zoom
   * from before does. */
  let fitting = untrack(() => viewports.get(view.map_id) === undefined);
  const centring = new Centring({
    aim: (id, zoom) => (id in picture.cards ? centredOn(picture.cards[id], canvasSize(), zoom) : null),
    viewport: () => panned.at(inset),
    ready: () => centreControl !== undefined && !fitting && mapWidth > 0 && canvasHeight > 0,
    held: () => held(panSurface()),
    busy: () => held(panSurface()) || inHand(panSurface()),
    inset: () => inset,
    moving: () => plays,
    pan: async (to, how) => (await centreControl?.pan(to, how)) ?? false,
  });
  onDestroy(() => centring.stop());

  const autoCentres = $derived(autoCentre.value === "on");
  const target = $derived(centreTarget(view.followed, picture.cards));
  const centre = $derived(
    centreButton(target, {
      autoCentre: autoCentres,
      inMiddle: target.card !== null && centring.inMiddle(target.card),
    }),
  );

  // After the map is drawn, which tells whether the canvas is rebuilt.
  $effect(() => {
    const shows = {
      on: autoCentres,
      followed: target.card === null ? null : target,
      canvas: canvases,
      empty: picture === NOTHING,
    };
    untrack(() => centring.shows(shows));
  });

  function clickCentre(event: MouseEvent) {
    // A double click switches it on, wherever the card is.
    if (centre.click === "switch off" && event.detail === 2) return;
    if (centre.click === "centre") centring.centreOn(target.card!);
    else if (centre.click !== null) autoCentre.pick(centre.click === "switch on" ? "on" : "off");
  }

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

  // Once an update has played, what has faded leaves the page. While it plays,
  // a card that gets focus doesn't bring itself into view: the view is
  // holding another card still.
  const plays = $derived(playback.moving !== null);
  $effect(() => {
    if (plays) return;
    untrack(() => {
      const leaving = (n: MapNode | MapEdge) => !(n.id in picture.cards) && !picture.lines.some((l) => l.id === n.id);
      if (nodes.some(leaving)) nodes = nodes.filter((n) => !leaving(n));
      if (edges.some(leaving)) edges = edges.filter((e) => !leaving(e));
    });
  });

  // Each card where the playing update has it.
  let canvasElement = $state<HTMLElement>();
  $effect(() => {
    if (canvasElement) placeCards(canvasElement, nodes, playback.moving?.cards ?? null);
  });

  // What an update brought is marked for a while.
  $effect(() => {
    const marked = playback.marked;
    untrack(() => {
      ({ nodes, edges } = withMarks(nodes, edges, marked));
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
    keepGrab(panSurface(), inset - lastInset);
    lastInset = inset;
  });

  function panSurface(): PanSurface | null {
    return document.querySelector<Element & PanSurface>(`#${CANVAS_ID} .svelte-flow__zoom`);
  }

  /** The size of the canvas: what a panel leaves of the map area. */
  function canvasSize() {
    return { width: mapWidth - (showing ? panelWidth : 0), height: canvasHeight };
  }

  /** Every move of the canvas's own: a pan, a zoom, a fit or a centring. */
  function setViewport(viewport: Viewport) {
    // Svelte Flow fits the map once it has cards, also if a blank one was dragged.
    if (nodes.length > 0) fitting = false;
    panned = new PannedView(viewport, inset);
    rememberView(panned);
    playback.viewMoved();
    centring.viewMoved();
  }

  /** Keeps `seen` for when the map next shows. The view of a tree that shows
   * with the web picked isn't kept: the web will be fitted (#688 D55). */
  function rememberView(seen: PannedView) {
    if (showsWeb || mapLayout.value !== "web") viewports.remember(view.map_id, seen.at(0));
  }

  // The notifications keep their corner, and what else is over the map makes
  // room: the Destinations box, the zoom controls and the "Fold … dead ends"
  // buttons. The controls stay when the box opens or closes.
  const corner = $derived(notificationCorner.value);
  const controlsCorner = $derived(corner.endsWith("left") ? "bottom-right" : "bottom-left");
  let canvasHeight = $state(0);
  let boxHeight = $state(0);
  let ribbonHeight = $state(0);
  const boxOpen = $derived(destinationsState.open && shownDestinations !== null);
  /** Whether the map area has the width for notifications beside the box. */
  let wide = $state(false);
  /** How far down the box and the ribbon beside or below it go, in px. With
   * the notifications top left they are at the bottom. */
  const destinationsHeight = $derived.by(() => {
    if (!boxOpen || corner === "top-left") return 0;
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
    const named = (map: MapView) => map.systems.find((s) => s.id === systemId)?.name;
    return named(view) ?? named(shown.view) ?? String(systemId);
  }

  /** What a click on a card, or Enter or Space on it, does: nothing if it has
   * left the map, and waits for the web's next picture to go. */
  function openCard(node: MapNode) {
    if (node.type === "deadEnds") {
      unfold((node as GroupNode).data.group.hub);
    } else if (node.type === "unknown") {
      openUnknown((node as UnknownNode).data.unknown);
    } else if (view.systems.some((s) => s.id === Number(node.id))) {
      openPanel.select(Number(node.id));
    }
  }

  /** Closes `node`'s own panel, if it is showing. Whether it was. */
  function closeCard(node: MapNode): boolean {
    return node.type === "system" && openPanel.closeOwn(Number(node.id));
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
    class:web={showsWeb}
    id={CANVAS_ID}
    tabindex="-1"
    role="region"
    aria-label="Map"
    bind:this={canvasElement}
    bind:clientHeight={canvasHeight}
    style:--destinations-height="{destinationsHeight}px"
    style:--marked="{MARKED}ms"
    onkeydowncapture={cardKeydown}
  >
    <MapCorners {corner} {controlsCorner} controls={showsWeb ? 5 : 4} low={canvasHeight < LOW_CANVAS} {boxOpen} bind:wide>
      {#snippet box()}
        {#if shownDestinations}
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
      {/snippet}
      <!-- What the map is busy with, which comes and goes without moving the
           rest, the signature prompts, the offers to remove signatures a scan didn't
           contain (#576), the kill warnings, the notices, then the undo toast
           nearest the corner (spec #316 §1.8, §14.4). -->
      {#snippet notifications()}
        <MapMessage text={web.message} />
        <SignaturePrompts mapId={view.map_id} prompts={view.prompts} {nameOf} {onError} />
        <RemovalOffers mapId={view.map_id} systems={view.systems} {onError} />
        <KillWarnings warnings={killWarnings} onCentre={centreOnSystem} {onError} />
        <Notices />
        <UndoToast mapId={view.map_id} {showsWeb} {takeTidyUp} {onError} />
      {/snippet}
      {#snippet folds()}
        {#each fold.unfolded as g (g.hub)}
          <button
            bind:this={foldButtons[g.hub]}
            onclick={() => foldAgain(g.hub)}
          >
            Fold {nameOf(g.hub)}'s {g.systems.length} dead ends
          </button>
        {/each}
      {/snippet}
    </MapCorners>
    {#if view.systems.length === 0 && shown.view.systems.length === 0}
      <p class="hint">
        {#if view.may_edit_homes}
          Add a home to start the map, then select a system to connect it to
          others.
        {:else}
          This map has no home yet. Its owner or a manager has to add one.
        {/if}
      </p>
    {:else}
      {#key canvases}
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
          autoPanOnNodeFocus={!plays}
          deleteKey={null}
          selectionKey={null}
          multiSelectionKey={null}
          proOptions={{ hideAttribution: true }}
          onnodeclick={({ node }) => openCard(node as MapNode)}
          onpaneclick={() => openPanel.select(null)}
          onedgeclick={({ edge }) => clickLine(edge.id)}
        >
          <Background gap={24} />
          <KeptChains {nodes} />
          <Controls showLock={false} fitViewOptions={FIT_VIEW} position={controlsCorner}>
            <CentreButton button={centre} onclick={clickCentre} bind:this={centreControl} />
            {#if showsWeb}
              <TidyUpButton off={!web.canTidyUp} onclick={() => web.tidyUp()} />
            {/if}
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
        onOpenUnknown={(key) => (openGhost = key)}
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
    /* Over the map and the panel, but under an open menu. */
    z-index: 9;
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

  .canvas :global(.svelte-flow__controls-button[aria-pressed="true"]) {
    background: color-mix(in srgb, var(--accent) 30%, var(--surface));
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

  /* While an update plays (#688 section 7), `--opacity` fades cards, lines
     and labels on top of whatever else dims them. */
  .canvas :global(.svelte-flow__node),
  .canvas :global(.svelte-flow__edge-label) {
    opacity: var(--opacity, 1);
  }

  .canvas :global(.svelte-flow__edge-path) {
    stroke-opacity: var(--opacity, 1);
  }

  /* One that comes out from under another, or goes back there. */
  .canvas :global(.svelte-flow__node[data-under]) {
    z-index: -1 !important;
  }

  .canvas :global(.svelte-flow__edge.leaving) {
    pointer-events: none;
  }

  /* EVE-Scout's imports (spec #131 §12.2): drawn in its blue, unless their
     life state has a colour, and dimmed with the systems on the map only
     through them. Each lights up on hover, next to the selected system or on
     the picked route. Hubs are never dimmed. */
  .canvas :global(.svelte-flow__edge.imported .svelte-flow__edge-path) {
    --xy-edge-stroke: var(--life-colour, var(--es));
  }

  .canvas :global(.svelte-flow__edge.imported:not(.near-selected, .on-route, .marked)) {
    opacity: 0.3;
  }

  .canvas :global(.connection-label.imported:not(.near-selected)) {
    opacity: calc(0.3 * var(--opacity, 1));
  }

  .canvas :global(.svelte-flow__node.import-only:not(.selected, .near-selected, .on-route)) {
    opacity: calc(0.45 * var(--opacity, 1));
  }

  /* Its card dims itself, all but its kills (spec #382 §7.2). */
  .canvas :global(.svelte-flow__node-deadEnds:not(.near-selected, .on-route, :hover)) {
    --dim: 0.45;
  }

  .canvas :global(.svelte-flow__edge-deadEnds:not(.near-selected, .on-route, .marked)) {
    opacity: 0.3;
  }

  .canvas :global(.svelte-flow__edge.imported:hover),
  .canvas :global(.svelte-flow__edge.imported:has(.lit)),
  .canvas :global(.connection-label.imported:hover),
  .canvas :global(.svelte-flow__node.import-only:hover) {
    opacity: var(--opacity, 1);
  }

  /* A chain that nothing anchors any more is dimmed as a whole (D11 of #745),
     selected, near the selected system or imported as well: hence `kept` twice. */
  .canvas :global(.svelte-flow__node.kept.kept),
  .canvas :global(.connection-label.kept.kept) {
    --dim: 1;
    opacity: calc(0.45 * var(--opacity, 1));
  }

  .canvas :global(.svelte-flow__edge.kept.kept) {
    opacity: 0.45;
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
    opacity: calc(0.55 * var(--opacity, 1));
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

  /* The line to an unknown system: drawn like a connection but dashed. */
  .canvas :global(.svelte-flow__edge-path.unknown-line) {
    stroke-dasharray: 2 4;
    opacity: 0.6;
  }

  .canvas :global(.svelte-flow__edge.cross-link path) {
    stroke-dasharray: 8 4;
  }

  /* A click between two dashes of a line counts too (#714). */
  .canvas :global(.svelte-flow__edge path.svelte-flow__edge-interaction) {
    stroke-dasharray: none;
  }

  /* What an update has just brought, in green for as long as `MARKED` (#688 D39): a frame
     around a card, a band under a line. */
  .canvas :global(.svelte-flow__node.marked)::after {
    content: "";
    position: absolute;
    inset: -6px;
    border: 3px solid var(--new);
    border-radius: 11px;
    pointer-events: none;
    animation: mark-fades var(--marked) both;
  }

  .canvas :global(.svelte-flow__edge path.mark) {
    fill: none;
    stroke: var(--new);
    stroke-width: 9;
    stroke-dasharray: none;
    stroke-opacity: var(--opacity, 1);
    opacity: 0.45;
    animation: line-mark-fades var(--marked) both;
  }

  @keyframes -global-mark-fades {
    0%,
    60% {
      opacity: 1;
    }
    100% {
      opacity: 0;
    }
  }

  @keyframes -global-line-mark-fades {
    0%,
    60% {
      opacity: 0.45;
    }
    100% {
      opacity: 0;
    }
  }

  /* A line of the web glows its whole way while it or its label is pointed at
     (#688 D21), faded lines as well. There each kind of line can be. */
  .canvas :global(.svelte-flow__edge path.glow) {
    fill: none;
    stroke: var(--accent);
    stroke-width: 11;
    stroke-linecap: round;
    stroke-dasharray: none;
    opacity: 0.35;
  }

  .canvas.web :global(.svelte-flow__edge:not(.leaving)) {
    pointer-events: visiblestroke;
  }

  .canvas.web :global(.svelte-flow__edge:has(.glow)) {
    opacity: 1;
  }

  .canvas.web :global(.connection-label) {
    pointer-events: all !important;
  }

  .canvas :global(.svelte-flow__edge-label) {
    font-size: 10px;
    color: var(--muted);
    background: var(--bg);
    padding: 0 3px;
    border-radius: 3px;
  }

  /* Svelte Flow sets `pointer-events: all` on a label inline. One that
     `opens` what its line does takes clicks itself, as it needn't be over the
     line (#255). Any other lets them through. */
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
    opacity: calc(0.5 * var(--opacity, 1));
  }

  /* One of the line's sigs is claimed for another connection too (spec
     #100 §9): its label carries a warning until someone fixes it. */
  .canvas :global(.connection-label.conflict) {
    color: var(--danger);
    font-weight: 600;
  }
</style>
