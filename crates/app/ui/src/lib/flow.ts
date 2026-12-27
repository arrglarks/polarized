/**
 * Turns the `active_map_view` topic into Svelte Flow nodes and edges, placed
 * by the automatic layout. Nobody can drag a system or draw a connection by
 * hand (#17); pan and zoom stay with Svelte Flow and are local.
 */
import { Position, type Edge, type Node } from "@xyflow/svelte";
import type {
  ConnectionLine,
  DeadEnds,
  MapView,
  PresenceEntry,
  RemovalPreview,
  SystemCard,
  SystemKills,
  UnknownSystem,
} from "./bindings";
import { totalKills, type CardKills } from "./kills";
import {
  clearSpot,
  labelBox,
  LABEL_BOX,
  LABEL_GAP,
  type Box,
  type Ends,
  type Point,
} from "./labelSpot";
import { CARD, layout, unknownKey, type TreeDirection } from "./layout";
import type { RouteMarks } from "./routeMarks";
import { isExpired } from "./unknown";

/** The tags where the picked route leaves this card by gate (`withRoute`). */
type RouteExits = { exits?: readonly string[] };

/** A system card, with the characters in it (see `withCharacters`) and its kills (`withKills`). */
export type SystemNode = Node<
  { card: SystemCard; characters?: PresenceEntry[]; kills?: CardKills | null } & RouteExits,
  "system"
>;
/** An unknown system's ghost card (#102). */
export type UnknownNode = Node<{ unknown: UnknownSystem }, "unknown">;
/** One hub's dead ends folded into a card (spec #131 §12.3), with all their kills. */
export type GroupNode = Node<
  { group: DeadEnds; kills?: CardKills | null } & RouteExits,
  "deadEnds"
>;
export type MapNode = SystemNode | UnknownNode | GroupNode;

/**
 * The end of a line its label sits at (#255): the one whose card has fewer
 * lines, so labels spread out with a hub's fan instead of piling up by it.
 * `null` (the same number at both ends) keeps it in the middle. Set by
 * `flowGraph` once every line is drawn.
 */
export type LabelEnd = "source" | "target" | null;

/** Where a line's label goes: at an end, or centred on a spot of its own. */
export type LabelPlace = LabelEnd | Point;

export type ConnectionPath = Edge<
  {
    collapsed: boolean;
    crossLink: boolean;
    line: ConnectionLine;
    labelPlace: LabelPlace;
    /** Next to the selected system, so its label lights up with it. */
    nearSelected?: boolean;
    /** On the picked route (`withRoute`), so its label isn't dimmed either. */
    onRoute?: boolean;
  },
  "connection"
>;
/** The dashed line from a system to one of its unknown systems, drawn like a connection. */
export type UnknownPath = Edge<
  { unknown: UnknownSystem; labelPlace: LabelPlace },
  "unknown"
>;
/** The line from a hub to its folded dead ends' card: not clickable. */
export type GroupPath = Edge<{ group: DeadEnds }, "deadEnds">;
export type MapEdge = ConnectionPath | UnknownPath | GroupPath;

/** The Svelte Flow node ID of `hub`'s folded dead ends' card. */
export function groupNodeId(hub: number): string {
  return `group:${hub}`;
}

/** The Svelte Flow node (and line) ID of unknown system `u`. */
export function unknownNodeId(u: UnknownSystem): string {
  return `unknown:${unknownKey(u)}`;
}

/**
 * The map's nodes and edges at `now`, with `selected` the selected system
 * and `openUnknown` (by `unknownKey`) the unknown system whose panel is
 * open. Both show as selected: opening an unknown system doesn't change the
 * selected system. Unknown systems expired at `now` are left out, card and
 * line, and take no room in the layout; `now` defaults to before anything
 * expires. Each of `groups` is a card past its hub, laid out like a dead
 * end (see `folded`, which leaves its systems out of `view`). Chains grow
 * in `direction`.
 */
export function flowGraph(
  view: MapView,
  selected: number | null,
  openUnknown: string | null = null,
  now: number = Number.NEGATIVE_INFINITY,
  groups: DeadEnds[] = [],
  direction: TreeDirection = "left-to-right",
): { nodes: MapNode[]; edges: MapEdge[] } {
  const live = view.unknowns.filter((u) => !isExpired(u, now));
  // A group takes the place of its dead ends in the layout, under an ID no
  // system has: minus its hub's.
  const input = {
    ...view,
    systems: [...view.systems, ...groups.map((g) => ({ id: -g.hub }))],
    connections: [
      ...view.connections,
      ...groups.map((g) => ({ id: groupNodeId(g.hub), a: g.hub, b: -g.hub, collapsed: false })),
    ],
    unknowns: live,
  };
  const laid = layout(input, direction);
  const fixed = {
    draggable: false,
    connectable: false,
    deletable: false,
    ...SIDES[direction],
  };
  const systems = view.systems.map(
    (card): SystemNode => ({
      id: String(card.id),
      type: "system",
      position: laid.positions[card.id],
      data: { card },
      ...fixed,
      selected: card.id === selected,
    }),
  );
  const shown = live.filter((u) => laid.unknowns[unknownKey(u)]);
  const ghosts = shown.map(
    (unknown): UnknownNode => ({
      id: unknownNodeId(unknown),
      type: "unknown",
      position: laid.unknowns[unknownKey(unknown)],
      data: { unknown },
      ...fixed,
      selected: unknownKey(unknown) === openUnknown,
    }),
  );
  const folds = groups.map(
    (group): GroupNode => ({
      id: groupNodeId(group.hub),
      type: "deadEnds",
      position: laid.positions[-group.hub],
      data: { group },
      ...fixed,
    }),
  );
  const foldLines = groups.map(
    (group): GroupPath => ({
      id: groupNodeId(group.hub),
      type: "deadEnds",
      source: String(group.hub),
      target: groupNodeId(group.hub),
      data: { group },
      ariaLabel: "Line to dead ends from EVE-Scout",
      selectable: false,
      deletable: false,
      focusable: false,
    }),
  );
  const lines = new Map(view.connections.map((c) => [c.id, c]));
  const connections = laid.edges.filter((e) => lines.has(e.id)).map(
    (e): ConnectionPath => ({
      id: e.id,
      type: "connection",
      source: String(e.source),
      target: String(e.target),
      data: {
        collapsed: e.collapsed,
        crossLink: e.crossLink,
        line: lines.get(e.id)!,
        labelPlace: null,
      },
      class: [e.collapsed && "collapsed", e.crossLink && "cross-link"]
        .filter(Boolean)
        .join(" "),
      ariaLabel: e.collapsed ? "Collapsed connection" : "Open connection",
      selectable: false,
      deletable: false,
      focusable: false,
    }),
  );
  const ghostLines = shown.map(
    (u): UnknownPath => ({
      id: unknownNodeId(u),
      type: "unknown",
      source: String(u.system),
      target: unknownNodeId(u),
      data: { unknown: u, labelPlace: null },
      ariaLabel: "Line to an unknown system",
      selectable: false,
      deletable: false,
      focusable: false,
    }),
  );
  const nodes = [...systems, ...folds, ...ghosts];
  const edges = [...connections, ...foldLines, ...ghostLines];
  return {
    nodes,
    edges:
      direction === "top-to-bottom" ? withLabelsAbove(nodes, edges) : withLabelEnds(edges),
  };
}

/** The sides of a card its lines leave from and arrive at. */
const SIDES = {
  "left-to-right": { sourcePosition: Position.Right, targetPosition: Position.Left },
  "top-to-bottom": { sourcePosition: Position.Bottom, targetPosition: Position.Top },
} as const;

/**
 * `edges` with each label's place, top to bottom. A label can be a little
 * wider than a card, so two in their lines' middles would overlap in a
 * hub's fan: each goes above its line's lower card instead, past the hub's
 * badge there, where siblings are far enough apart for it. Only one line of the tree
 * comes in there; any other line (a cross-link, or a second connection
 * between the same two systems) gets a spot clear of the cards and of the
 * labels already placed.
 */
function withLabelsAbove(nodes: MapNode[], edges: MapEdge[]): MapEdge[] {
  const at = new Map(nodes.map((n) => [n.id, n.position]));
  // Each card, with the label above it, which sticks out on both sides.
  const out = (LABEL_BOX.width - CARD.width) / 2;
  const taken = nodes.map(({ position: { x, y } }): Box => [
    x - out,
    y - LABEL_GAP - LABEL_BOX.height,
    x + CARD.width + out,
    y + CARD.height,
  ]);
  const above = new Set<string>();
  return edges.map((e) => {
    if (!labelled(e)) return e;
    const [from, to] = [at.get(e.source)!, at.get(e.target)!];
    const crossLink = e.type === "connection" && e.data!.crossLink;
    if (!crossLink && !above.has(e.target)) {
      above.add(e.target);
      return labelledAt(e, {
        x: to.x + CARD.width / 2,
        y: to.y - LABEL_GAP - LABEL_BOX.height / 2,
      });
    }
    const ends: Ends = {
      ...SIDES["top-to-bottom"],
      sourceX: from.x + CARD.width / 2,
      sourceY: from.y + CARD.height,
      targetX: to.x + CARD.width / 2,
      targetY: to.y,
    };
    const spot = clearSpot(ends, taken);
    taken.push(labelBox(spot));
    return labelledAt(e, spot);
  });
}

/**
 * `edges` with each labelled line's `labelPlace`, left to right, counting
 * every line drawn at a card: connections, lines to unknown systems and to
 * a folded group card. A card's lines in meet at its left and its lines out
 * at its right, so two labels sent to the same side of a card would sit on
 * top of each other: those stay in their lines' middles.
 */
function withLabelEnds(edges: MapEdge[]): MapEdge[] {
  const linesAt = tally(edges.flatMap((e) => [e.source, e.target]));
  const fewer = (e: MapEdge): LabelEnd => {
    const source = linesAt.get(e.source)!;
    const target = linesAt.get(e.target)!;
    return source < target ? "source" : target < source ? "target" : null;
  };
  const side = (e: MapEdge, end: "source" | "target") => `${e[end]} ${end}`;
  const labelsAt = tally(
    edges.flatMap((e) => {
      const end = labelled(e) ? fewer(e) : null;
      return end === null ? [] : [side(e, end)];
    }),
  );
  return edges.map((e) => {
    if (!labelled(e)) return e;
    const end = fewer(e);
    const alone = end !== null && labelsAt.get(side(e, end)) === 1;
    return labelledAt(e, alone ? end : null);
  });
}

/** Whether line `e` has a label: a connection or a line to an unknown system. */
function labelled(e: MapEdge): e is ConnectionPath | UnknownPath {
  return e.type === "connection" || e.type === "unknown";
}

/** Line `e` with its label at `labelPlace`. */
function labelledAt<E extends ConnectionPath | UnknownPath>(
  e: E,
  labelPlace: LabelPlace,
): E {
  return { ...e, data: { ...e.data!, labelPlace } };
}

/** How many times each of `keys` comes up. */
function tally(keys: string[]): Map<string, number> {
  const counts = new Map<string, number>();
  for (const k of keys) counts.set(k, (counts.get(k) ?? 0) + 1);
  return counts;
}

/**
 * The systems `n` stands for: its own (for a system card), the one it
 * hangs off (for a ghost card), or the folded dead ends (for a group card).
 */
function systemsOf(n: MapNode | MapEdge): number[] {
  switch (n.type) {
    case "system":
      return [n.data!.card.id];
    case "unknown":
      return [n.data!.unknown.system];
    case "deadEnds":
      return n.data!.group.systems;
    default:
      return [];
  }
}

/** A connection and the system at its far end, outlined on the map. */
export type Outline = { connection: string; system: number };

/** `classes` (one space-separated string) with `name` on or off. */
function toggled(classes: unknown, name: string, on: boolean): string {
  const own = String(classes ?? "")
    .split(" ")
    .filter((c) => c !== "" && c !== name);
  if (on) own.push(name);
  return own.join(" ");
}

/**
 * `nodes` and `edges` with `outline`'s connection and system outlined, and
 * nothing else. Leaves the layout and other classes alone.
 */
export function withOutline(
  nodes: MapNode[],
  edges: MapEdge[],
  outline: Outline | null,
): { nodes: MapNode[]; edges: MapEdge[] } {
  return {
    nodes: nodes.map((n) => ({
      ...n,
      class: toggled(
        n.class,
        "outlined",
        n.type === "system" && n.data.card.id === outline?.system,
      ),
    })),
    edges: edges.map((e) => ({
      ...e,
      class: toggled(e.class, "outlined", e.id === outline?.connection),
    })),
  };
}

/**
 * `nodes` and `edges` with a previewed cascade removal on them: what it
 * takes is `removing` (struck out), and a pin it leaves alone is
 * `lone-pin`. The unknown systems of a system it takes go with it, and a
 * group card with any of its dead ends. `null` clears both. Leaves the layout and other classes alone.
 */
export function withRemoval(
  nodes: MapNode[],
  edges: MapEdge[],
  removal: RemovalPreview | null,
): { nodes: MapNode[]; edges: MapEdge[] } {
  const systems = new Set(removal?.systems ?? []);
  const pins = new Set(removal?.lone_pins ?? []);
  const connections = new Set(removal?.connections ?? []);
  return {
    nodes: nodes.map((n) => {
      const ids = systemsOf(n);
      const removing = toggled(n.class, "removing", ids.some((id) => systems.has(id)));
      const lonePin = n.type === "system" && pins.has(ids[0]);
      return { ...n, class: toggled(removing, "lone-pin", lonePin) };
    }),
    edges: edges.map((e) => ({
      ...e,
      class: toggled(
        e.class,
        "removing",
        e.type === "connection"
          ? connections.has(e.id)
          : systemsOf(e).some((id) => systems.has(id)),
      ),
    })),
  };
}

/**
 * `nodes` and `edges` with the picked route's `marks`, and nothing else's:
 * its cards and lines are `on-route`, a line flown to its source is
 * `backwards` too, the card pointed at in the ribbon is `pointed`, and a card
 * it leaves by gate has the tags for that. Leaves the layout and other
 * classes alone.
 */
export function withRoute(
  nodes: MapNode[],
  edges: MapEdge[],
  marks: RouteMarks,
): { nodes: MapNode[]; edges: MapEdge[] } {
  return {
    nodes: nodes.map((n) => {
      if (n.type === "unknown") return n;
      const onRoute = toggled(n.class, "on-route", marks.cards.has(n.id));
      return {
        ...n,
        class: toggled(onRoute, "pointed", n.id === marks.pointed),
        data: { ...n.data, exits: marks.exits.get(n.id) ?? [] },
      } as SystemNode | GroupNode;
    }),
    edges: edges.map((e) => {
      const to = marks.lines.get(e.id);
      const onRoute = to !== undefined;
      const classes = toggled(e.class, "on-route", onRoute);
      const marked = { ...e, class: toggled(classes, "backwards", to === e.source) };
      return marked.type === "connection"
        ? { ...marked, data: { ...marked.data!, onRoute } }
        : marked;
    }),
  };
}

/**
 * `nodes` and `edges` marked for EVE-Scout's imports (spec #131 §12.2), as
 * the view says: `imported` connections, `import-only` systems and `hub`s.
 * Next to the `selected` system, cards and lines are `near-selected`, so
 * selecting a hub brings its whole fan forward, its folded dead ends' card
 * too, and each line's label with it (`nearSelected`, as labels are drawn
 * apart from their line). Leaves the layout and other classes alone.
 */
export function withImports(
  nodes: MapNode[],
  edges: MapEdge[],
  selected: number | null,
): { nodes: MapNode[]; edges: MapEdge[] } {
  const at = String(selected);
  const touches = (e: MapEdge) =>
    e.type !== "unknown" && selected !== null && (e.source === at || e.target === at);
  const near = new Set(
    edges.filter(touches).map((e) => (e.source === at ? e.target : e.source)),
  );
  return {
    nodes: nodes.map((n) => {
      if (n.type === "deadEnds") return { ...n, class: toggled(n.class, "near-selected", near.has(n.id)) };
      if (n.type !== "system") return n;
      const card = n.data.card;
      const classes = toggled(toggled(n.class, "import-only", card.import_only), "hub", card.hub);
      return { ...n, class: toggled(classes, "near-selected", near.has(n.id)) };
    }),
    edges: edges.map((e) => {
      const near = touches(e);
      if (e.type !== "connection") return { ...e, class: toggled(e.class, "near-selected", near) };
      const imported = e.data!.line.eve_scout_entry !== null;
      return {
        ...e,
        class: toggled(toggled(e.class, "imported", imported), "near-selected", near),
        data: { ...e.data!, nearSelected: near },
      };
    }),
  };
}

/**
 * `nodes` with the characters in each system on its card. Leaves the layout
 * and ghost cards alone.
 */
export function withCharacters(
  nodes: MapNode[],
  onCards: Map<number, PresenceEntry[]>,
): MapNode[] {
  return nodes.map((n) =>
    n.type === "system"
      ? { ...n, data: { ...n.data, characters: onCards.get(n.data.card.id) ?? [] } }
      : n,
  );
}

/**
 * `nodes` with each system's recent kills on its card, and on a group card
 * those of all its dead ends. Leaves the layout and ghost cards alone.
 */
export function withKills(
  nodes: MapNode[],
  bySystem: ReadonlyMap<number, SystemKills>,
): MapNode[] {
  return nodes.map((n) => {
    if (n.type === "unknown") return n;
    const kills = totalKills(bySystem, systemsOf(n));
    return { ...n, data: { ...n.data, kills } } as SystemNode | GroupNode;
  });
}

/**
 * `next` with each card's measured size from `previous`, by node ID. Svelte
 * Flow draws a line only between cards it has measured, and treats a card
 * laid out again as a new node: without its size, every line would leave
 * the page on each push until the cards were measured again.
 */
export function keepMeasured(next: MapNode[], previous: MapNode[]): MapNode[] {
  const sizes = new Map(previous.map((n) => [n.id, n.measured]));
  return next.map((n) => {
    const measured = sizes.get(n.id);
    return measured ? { ...n, measured } : n;
  });
}
