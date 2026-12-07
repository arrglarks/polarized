/**
 * Turns the `active_map_view` topic into Svelte Flow nodes and edges, placed
 * by the automatic layout. Nobody can drag a system or draw a connection by
 * hand (#17); pan and zoom stay with Svelte Flow and are local.
 */
import type { Edge, Node } from "@xyflow/svelte";
import type { ConnectionLine, MapView, SystemCard } from "./bindings";
import { layout } from "./layout";

export type SystemNode = Node<{ card: SystemCard }, "system">;
export type ConnectionEdge = Edge<
  { collapsed: boolean; crossLink: boolean; line: ConnectionLine },
  "connection"
>;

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
  const lines = new Map(view.connections.map((c) => [c.id, c]));
  const edges = laid.edges.map(
    (e): ConnectionEdge => ({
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
