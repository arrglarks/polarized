/**
 * Turns the `active_map_view` topic into Svelte Flow nodes and edges, placed
 * by the automatic layout. Nobody can drag a system or draw a connection by
 * hand (#17); pan and zoom stay with Svelte Flow and are local.
 */
import type { Edge, Node } from "@xyflow/svelte";
import type {
  ConnectionLine,
  MapView,
  PresenceEntry,
  RemovalPreview,
  SystemCard,
  UnknownSystem,
} from "./bindings";
import { layout, unknownKey } from "./layout";
import { isExpired } from "./unknown";

/** A system card, with the characters in it (see `withCharacters`). */
export type SystemNode = Node<{ card: SystemCard; characters?: PresenceEntry[] }, "system">;
/** An unknown system's ghost card (#102). */
export type UnknownNode = Node<{ unknown: UnknownSystem }, "unknown">;
export type MapNode = SystemNode | UnknownNode;

export type ConnectionPath = Edge<
  { collapsed: boolean; crossLink: boolean; line: ConnectionLine },
  "connection"
>;
/** The dashed line from a system to one of its unknown systems, drawn like a connection. */
export type UnknownPath = Edge<{ unknown: UnknownSystem }, "unknown">;
export type MapEdge = ConnectionPath | UnknownPath;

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
 * expires.
 */
export function flowGraph(
  view: MapView,
  selected: number | null,
  openUnknown: string | null = null,
  now: number = Number.NEGATIVE_INFINITY,
): { nodes: MapNode[]; edges: MapEdge[] } {
  const live = view.unknowns.filter((u) => !isExpired(u, now));
  const laid = layout({ ...view, unknowns: live });
  const fixed = { draggable: false, connectable: false, deletable: false };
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
  const lines = new Map(view.connections.map((c) => [c.id, c]));
  const connections = laid.edges.map(
    (e): ConnectionPath => ({
      id: e.id,
      type: "connection",
      source: String(e.source),
      target: String(e.target),
      data: {
        collapsed: e.collapsed,
        crossLink: e.crossLink,
        line: lines.get(e.id)!,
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
      data: { unknown: u },
      ariaLabel: "Line to an unknown system",
      selectable: false,
      deletable: false,
      focusable: false,
    }),
  );
  return { nodes: [...systems, ...ghosts], edges: [...connections, ...ghostLines] };
}

/** The system `n` is (for a system card) or hangs off (for a ghost card). */
function systemOf(n: MapNode): number {
  return n.type === "unknown" ? n.data.unknown.system : n.data.card.id;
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
 * `lone-pin`. The unknown systems of a system it takes go with it. `null`
 * clears both. Leaves the layout and other classes alone.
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
      const id = systemOf(n);
      const removing = toggled(n.class, "removing", systems.has(id));
      const lonePin = n.type === "system" && pins.has(id);
      return { ...n, class: toggled(removing, "lone-pin", lonePin) };
    }),
    edges: edges.map((e) => ({
      ...e,
      class: toggled(
        e.class,
        "removing",
        e.type === "unknown" ? systems.has(e.data!.unknown.system) : connections.has(e.id),
      ),
    })),
  };
}

/**
 * `nodes` and `edges` marked for EVE-Scout's imports (spec #131 §12.2), as
 * the view says: `imported` connections, `import-only` systems and `hub`s.
 * Next to the `selected` system, cards and lines are `near-selected`, so
 * selecting a hub brings its whole fan forward. Leaves the layout and
 * other classes alone.
 */
export function withImports(
  nodes: MapNode[],
  edges: MapEdge[],
  selected: number | null,
): { nodes: MapNode[]; edges: MapEdge[] } {
  const at = String(selected);
  const touches = (e: MapEdge) =>
    e.type === "connection" && selected !== null && (e.source === at || e.target === at);
  const near = new Set(
    edges.filter(touches).map((e) => (e.source === at ? e.target : e.source)),
  );
  return {
    nodes: nodes.map((n) => {
      if (n.type !== "system") return n;
      const card = n.data.card;
      const classes = toggled(toggled(n.class, "import-only", card.import_only), "hub", card.hub);
      return { ...n, class: toggled(classes, "near-selected", near.has(n.id)) };
    }),
    edges: edges.map((e) => {
      const imported = e.type === "connection" && e.data!.line.eve_scout_entry !== null;
      return { ...e, class: toggled(toggled(e.class, "imported", imported), "near-selected", touches(e)) };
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
