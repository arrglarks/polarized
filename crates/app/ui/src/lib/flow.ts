/**
 * Turns the `active_map_view` topic into Svelte Flow nodes and edges, placed
 * by the automatic layout. Nobody can drag a system or draw a connection by
 * hand (#17); pan and zoom stay with Svelte Flow and are local.
 */
import type { Edge, Node } from "@xyflow/svelte";
import type { MapView, PresenceEntry, SystemCard } from "./bindings";
import { layout } from "./layout";

/** A system card, with the characters in it (see `withPilots`). */
export type SystemNode = Node<
  { card: SystemCard; pilots?: PresenceEntry[]; now?: number },
  "system"
>;
export type ConnectionEdge = Edge<{ collapsed: boolean; crossLink: boolean }>;

export function flowGraph(
  view: MapView,
  selected: number | null,
): { nodes: SystemNode[]; edges: ConnectionEdge[] } {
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
  const edges = laid.edges.map(
    (e): ConnectionEdge => ({
      id: e.id,
      source: String(e.source),
      target: String(e.target),
      data: { collapsed: e.collapsed, crossLink: e.crossLink },
      class: [e.collapsed && "collapsed", e.crossLink && "cross-link"]
        .filter(Boolean)
        .join(" "),
      label: e.collapsed ? "collapsed" : undefined,
      ariaLabel: e.collapsed ? "Collapsed connection" : "Open connection",
      selectable: false,
      deletable: false,
      focusable: false,
    }),
  );
  return { nodes, edges };
}

/**
 * `nodes` with the characters in each system on its card, as of `now`
 * (UTC ms, for staleness). Leaves the layout alone.
 */
export function withPilots(
  nodes: SystemNode[],
  onCards: Map<number, PresenceEntry[]>,
  now: number,
): SystemNode[] {
  return nodes.map((n) => ({
    ...n,
    data: { ...n.data, pilots: onCards.get(n.data.card.id) ?? [], now },
  }));
}
