/**
 * Turns the `active_map_view` topic, and the picture a layout made of it,
 * into Svelte Flow nodes and edges. Nobody can drag a system or draw a
 * connection by hand (#17); pan and zoom stay with Svelte Flow and are
 * local.
 */
import type { Edge, Node } from "@xyflow/svelte";
import type {
  ConnectionLine,
  DeadEnds,
  KeptBy,
  KeptChain,
  MapView,
  PresenceEntry,
  RemovalPreview,
  SystemCard,
  SystemKills,
  UnknownSystem,
} from "./bindings";
import type { Folded } from "./folding";
import { totalKills, type CardKills } from "./kills";
import type { Moment } from "./motion";
import {
  groupCardId,
  systemCardId,
  unknownCardId,
  unknownKey,
  type LabelSpot,
  type LineRoute,
  type Picture,
  type Point,
  type ShownMap,
} from "./picture";
import type { RouteMarks } from "./routeMarks";

/** The tags where the picked route leaves this card by gate (`withRoute`). */
type RouteExits = { exits?: readonly string[] };

/** On the topmost card of a chain that nothing anchors, what keeps the chain
 * (`withKept`): the text goes above that card. */
type Topmost = { keptBy?: KeptBy };

/** A system card, with the characters in it (see `withCharacters`) and its kills (`withKills`). */
export type SystemNode = Node<
  { card: SystemCard; characters?: PresenceEntry[]; kills?: CardKills | null } & RouteExits & Topmost,
  "system"
>;
/** An unknown system's ghost card (#102). */
export type UnknownNode = Node<{ unknown: UnknownSystem } & Topmost, "unknown">;
/** One hub's dead ends folded into a card (spec #131 §12.3), with all their kills. */
export type GroupNode = Node<
  { group: DeadEnds; kills?: CardKills | null } & RouteExits & Topmost,
  "deadEnds"
>;
export type MapNode = SystemNode | UnknownNode | GroupNode;

/** How a line is drawn, as the layout says: its route and its label's spot. */
type Drawn = {
  route: LineRoute;
  label: LabelSpot | null;
  /** In a chain that nothing anchors (`withKept`), so its label is dimmed. */
  kept?: boolean;
};

export type ConnectionPath = Edge<
  Drawn & {
    collapsed: boolean;
    line: ConnectionLine;
    /** Next to the selected system, so its label lights up with it. */
    nearSelected?: boolean;
    /** On the picked route (`withRoute`), so its label isn't dimmed either. */
    onRoute?: boolean;
  },
  "connection"
>;
/** The dashed line from a system to one of its unknown systems, drawn like a connection. */
export type UnknownPath = Edge<Drawn & { unknown: UnknownSystem }, "unknown">;
/** The line from a hub to its folded dead ends' card: not clickable. */
export type GroupPath = Edge<Drawn & { group: DeadEnds }, "deadEnds">;
export type MapEdge = ConnectionPath | UnknownPath | GroupPath;

/** What the map draws: enough for a layout, and what the cards and lines say. */
export interface DrawnMap extends ShownMap {
  systems: SystemCard[];
  connections: ConnectionLine[];
  unknowns: UnknownSystem[];
  groups: DeadEnds[];
}

/** What the map draws of a folded view: its cards and lines, and the folded groups. */
export function drawnMap({ view, groups }: Pick<Folded, "view" | "groups">): DrawnMap {
  return {
    homes: view.homes,
    systems: view.systems,
    connections: view.connections,
    unknowns: view.unknowns,
    groups,
  };
}

/**
 * `map`'s cards and lines as nodes and edges, where `picture` has them. What
 * only one of the two has is left out. `selected` is the selected system and
 * `openUnknown` (by `unknownKey`) the unknown system whose row is open in the
 * System panel. Both show as selected. An unknown system's card takes neither
 * focus nor Svelte Flow's own selection: a click on it is about the system it
 * leads out of (#731).
 */
export function flowGraph(
  map: DrawnMap,
  picture: Picture,
  selected: number | null = null,
  openUnknown: string | null = null,
): { nodes: MapNode[]; edges: MapEdge[] } {
  /** What every node has; none for a card that isn't in the picture. */
  const placed = (id: string) => {
    const position: Point | undefined = picture.cards[id];
    return position ? [{ id, position, draggable: false, connectable: false, deletable: false }] : [];
  };
  const nodes: MapNode[] = [
    ...map.systems.flatMap((card) =>
      placed(systemCardId(card.id)).map((node): SystemNode => ({
        ...node,
        type: "system",
        data: { card },
        selected: card.id === selected,
      })),
    ),
    ...map.groups.flatMap((group) =>
      placed(groupCardId(group.hub)).map((node): GroupNode => ({
        ...node,
        type: "deadEnds",
        data: { group },
      })),
    ),
    ...map.unknowns.flatMap((unknown) =>
      placed(unknownCardId(unknown)).map((node): UnknownNode => ({
        ...node,
        type: "unknown",
        data: { unknown },
        selected: unknownKey(unknown) === openUnknown,
        selectable: false,
        focusable: false,
      })),
    ),
  ];
  const connections = new Map(map.connections.map((c) => [c.id, c]));
  const groups = new Map(map.groups.map((g) => [groupCardId(g.hub), g]));
  const unknowns = new Map(map.unknowns.map((u) => [unknownCardId(u), u]));
  const edges = picture.lines.flatMap(({ id, source, target, route, label, dashed }): MapEdge[] => {
    const common = { id, source, target, selectable: false, deletable: false, focusable: false };
    const drawn = { route, label };
    const line = connections.get(id);
    if (line) {
      return [
        {
          ...common,
          type: "connection",
          data: { ...drawn, collapsed: line.collapsed, line },
          class: [line.collapsed && "collapsed", dashed && "cross-link"].filter(Boolean).join(" "),
          ariaLabel: line.collapsed ? "Collapsed connection" : "Open connection",
        },
      ];
    }
    const group = groups.get(id);
    if (group) {
      const ariaLabel = "Line to dead ends from EVE-Scout";
      return [{ ...common, type: "deadEnds", data: { ...drawn, group }, ariaLabel }];
    }
    const unknown = unknowns.get(id);
    if (unknown) {
      const ariaLabel = "Line to an unknown system";
      return [{ ...common, type: "unknown", data: { ...drawn, unknown }, ariaLabel }];
    }
    return [];
  });
  // Lines out of one system run together at first, and a click there takes the
  // last one drawn: a connection's, before an unknown system's.
  const under = edges.filter((e) => e.type === "unknown");
  return { nodes, edges: [...under, ...edges.filter((e) => e.type !== "unknown")] };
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

/** The higher up of `p` and `q`; at the same height the one further left. */
function higher(p: MapNode, q: MapNode): MapNode {
  const lower = q.position.y - p.position.y || q.position.x - p.position.x;
  return lower < 0 ? q : p;
}

/**
 * `nodes` and `edges` with those of the `chains` that nothing anchors `kept`,
 * which dims them (D11 of #745), and nothing else. The topmost card of each
 * says why. Leaves the layout and other classes alone.
 */
export function withKept(
  nodes: MapNode[],
  edges: MapEdge[],
  chains: readonly KeptChain[],
): { nodes: MapNode[]; edges: MapEdge[] } {
  const systems = new Set(chains.flatMap((c) => c.systems));
  const isKept = (n: MapNode | MapEdge) => systemsOf(n).some((id) => systems.has(id));
  const topmost = new Map(
    chains.flatMap(({ systems, by }) => {
      const cards = nodes.filter((n) => systemsOf(n).some((id) => systems.includes(id)));
      return cards.length > 0 ? [[cards.reduce(higher).id, by] as const] : [];
    }),
  );
  return {
    nodes: nodes.map((n) => {
      const data = { ...n.data, keptBy: topmost.get(n.id) };
      return { ...n, class: toggled(n.class, "kept", isKept(n)), data } as MapNode;
    }),
    edges: edges.map((e) => {
      const kept = e.type === "connection" ? systems.has(e.data!.line.a) : isKept(e);
      return { ...e, class: toggled(e.class, "kept", kept), data: { ...e.data!, kept } } as MapEdge;
    }),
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
 * `nodes` and `edges` with what an update has just brought `marked` (#688
 * D39), and nothing else. Leaves the layout and other classes alone.
 */
export function withMarks(
  nodes: MapNode[],
  edges: MapEdge[],
  marked: ReadonlySet<string>,
): { nodes: MapNode[]; edges: MapEdge[] } {
  return {
    nodes: nodes.map((n) => ({ ...n, class: toggled(n.class, "marked", marked.has(n.id)) })),
    edges: edges.map((e) => ({ ...e, class: toggled(e.class, "marked", marked.has(e.id)) })),
  };
}

/**
 * `nodes` and `edges`, and with them the cards and lines of `previous` that
 * have left the map but still show in `moving` as an update plays (#688
 * D36). Those can't be clicked or focused any more.
 */
export function withLeaving(
  nodes: MapNode[],
  edges: MapEdge[],
  previous: { nodes: MapNode[]; edges: MapEdge[] },
  moving: Moment | null,
): { nodes: MapNode[]; edges: MapEdge[] } {
  if (moving === null) return { nodes, edges };
  const shown = new Set(nodes.map((n) => n.id));
  const drawn = new Set(edges.map((e) => e.id));
  const lines = new Set(moving.lines.map((l) => l.id));
  return {
    nodes: [
      ...previous.nodes
        .filter((n) => n.id in moving.cards && !shown.has(n.id))
        .map(
          (n) =>
            ({
              ...n,
              class: toggled(n.class, "leaving", true),
              selected: false,
              focusable: false,
              domAttributes: { inert: true },
            }) as MapNode,
        ),
      ...nodes,
    ],
    edges: [
      ...previous.edges
        .filter((e) => lines.has(e.id) && !drawn.has(e.id))
        .map((e) => ({ ...e, class: toggled(e.class, "leaving", true) })),
      ...edges,
    ],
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
