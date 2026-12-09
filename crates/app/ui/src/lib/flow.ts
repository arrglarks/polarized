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
} from "./bindings";
import { layout } from "./layout";

/** A system card, with the characters in it (see `withCharacters`). */
export type SystemNode = Node<{ card: SystemCard; characters?: PresenceEntry[] }, "system">;
export type ConnectionPath = Edge<
  { collapsed: boolean; crossLink: boolean; line: ConnectionLine },
  "connection"
>;

export function flowGraph(
  view: MapView,
  selected: number | null,
): { nodes: SystemNode[]; edges: ConnectionPath[] } {
  const laid = layout(view);
  const nodes = view.systems.map(
    (card): SystemNode => ({
      id: String(card.id),
      type: "system",
      position: laid.positions[card.id],
      data: { card },
      draggable: false,
      connectable: false,
      deletable: false,
      selected: card.id === selected,
    }),
  );
  const lines = new Map(view.connections.map((c) => [c.id, c]));
  const edges = laid.edges.map(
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
  return { nodes, edges };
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
  nodes: SystemNode[],
  edges: ConnectionPath[],
  outline: Outline | null,
): { nodes: SystemNode[]; edges: ConnectionPath[] } {
  return {
    nodes: nodes.map((n) => ({
      ...n,
      class: toggled(n.class, "outlined", n.data.card.id === outline?.system),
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
 * `lone-pin`. `null` clears both. Leaves the layout and other classes alone.
 */
export function withRemoval(
  nodes: SystemNode[],
  edges: ConnectionPath[],
  removal: RemovalPreview | null,
): { nodes: SystemNode[]; edges: ConnectionPath[] } {
  const systems = new Set(removal?.systems ?? []);
  const pins = new Set(removal?.lone_pins ?? []);
  const connections = new Set(removal?.connections ?? []);
  return {
    nodes: nodes.map((n) => {
      const id = n.data.card.id;
      const removing = toggled(n.class, "removing", systems.has(id));
      return { ...n, class: toggled(removing, "lone-pin", pins.has(id)) };
    }),
    edges: edges.map((e) => ({
      ...e,
      class: toggled(e.class, "removing", connections.has(e.id)),
    })),
  };
}

/**
 * `nodes` with the characters in each system on its card. Leaves the layout
 * alone.
 */
export function withCharacters(
  nodes: SystemNode[],
  onCards: Map<number, PresenceEntry[]>,
): SystemNode[] {
  return nodes.map((n) => ({
    ...n,
    data: { ...n.data, characters: onCards.get(n.data.card.id) ?? [] },
  }));
}
