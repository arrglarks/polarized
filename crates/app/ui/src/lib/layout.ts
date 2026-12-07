/**
 * The map's layout: where each system card sits (GLOSSARY "Layout", #17).
 *
 * Worked out from the map alone and never stored, so every member sees the
 * same picture:
 *
 * - Each home's chain is a tree, laid out left to right by dagre and stacked
 *   top to bottom in the order of the home list.
 * - The tree is a breadth-first spanning tree from the home that visits
 *   neighbours in system-ID order, so the first route by system ID wins. Any
 *   other connection is a cross-link and doesn't affect positions.
 * - Collapsed connections count like open ones, so collapsing a hole doesn't
 *   make the chain jump.
 * - Systems no home reaches go in a group below the chains: connected ones as
 *   their own small trees, single pinned systems in rows.
 * - Everything is sorted by system ID before dagre runs, so input order never
 *   matters.
 */
import dagre from "@dagrejs/dagre";

export interface LayoutInput {
  /** Home systems in the map's home-list order. */
  homes: number[];
  systems: { id: number }[];
  connections: { id: string; a: number; b: number; collapsed: boolean }[];
}

export interface Position {
  x: number;
  y: number;
}

export interface LaidEdge {
  id: string;
  /** The end nearer the home (or further left, for a cross-link). */
  source: number;
  target: number;
  collapsed: boolean;
  /** Not part of the tree: it closes a loop or joins two chains. */
  crossLink: boolean;
}

export interface Layout {
  /** Top-left corner of each system's card. */
  positions: Record<number, Position>;
  /** Every connection between two shown systems, ordered by ID. */
  edges: LaidEdge[];
}

/** Size of a system card, in pixels. */
export const CARD = { width: 168, height: 64 } as const;
const NODE_SEP = 14;
/** Gap between columns: wide enough for a connection's countdown label. */
const RANK_SEP = 150;
/** Vertical gap between chains and before the group below them. */
const GROUP_GAP = 40;
/** Single systems per row in the group below the chains. */
const ROW_LENGTH = 6;

interface Tree {
  members: number[];
  edges: [number, number][];
}

export function layout(input: LayoutInput): Layout {
  const ids = [...new Set(input.systems.map((s) => s.id))].sort(byNumber);
  const shown = new Set(ids);
  const connections = input.connections
    .filter((c) => c.a !== c.b && shown.has(c.a) && shown.has(c.b))
    .map((c) => ({ ...c, low: Math.min(c.a, c.b), high: Math.max(c.a, c.b) }))
    .sort((p, q) => p.low - q.low || p.high - q.high);

  const neighbours = new Map<number, number[]>(ids.map((id) => [id, []]));
  for (const c of connections) {
    neighbours.get(c.low)!.push(c.high);
    neighbours.get(c.high)!.push(c.low);
  }
  for (const list of neighbours.values()) list.sort(byNumber);

  const homes = new Set(input.homes.filter((h) => shown.has(h)));
  const parent = new Map<number, number>();
  const visited = new Set<number>();
  const spanningTree = (root: number): Tree => {
    const tree: Tree = { members: [root], edges: [] };
    visited.add(root);
    for (let i = 0; i < tree.members.length; i++) {
      const at = tree.members[i];
      for (const next of neighbours.get(at)!) {
        // Another home starts its own chain.
        if (visited.has(next) || homes.has(next)) continue;
        visited.add(next);
        parent.set(next, at);
        tree.members.push(next);
        tree.edges.push([at, next]);
      }
    }
    return tree;
  };

  const chains = [...homes].map(spanningTree);
  const others: Tree[] = [];
  for (const id of ids) {
    if (!visited.has(id)) others.push(spanningTree(id));
  }

  const positions: Record<number, Position> = {};
  let y = 0;
  const place = (tree: Tree) => {
    const placed = layoutTree(tree);
    let height = 0;
    for (const [id, p] of placed) {
      positions[id] = { x: p.x, y: p.y + y };
      height = Math.max(height, p.y + CARD.height);
    }
    y += height + GROUP_GAP;
  };
  chains.forEach(place);
  others.filter((t) => t.members.length > 1).forEach(place);
  const singles = others.filter((t) => t.members.length === 1).map((t) => t.members[0]);
  singles.forEach((id, i) => {
    const row = Math.floor(i / ROW_LENGTH);
    positions[id] = {
      x: (i % ROW_LENGTH) * (CARD.width + NODE_SEP),
      y: y + row * (CARD.height + NODE_SEP),
    };
  });

  const edges = connections.map((c): LaidEdge => {
    const common = { id: c.id, collapsed: c.collapsed };
    if (parent.get(c.high) === c.low) {
      return { ...common, source: c.low, target: c.high, crossLink: false };
    }
    if (parent.get(c.low) === c.high) {
      return { ...common, source: c.high, target: c.low, crossLink: false };
    }
    const [p, q] = [positions[c.low], positions[c.high]];
    const lowFirst = p.x < q.x || (p.x === q.x && p.y <= q.y);
    return lowFirst
      ? { ...common, source: c.low, target: c.high, crossLink: true }
      : { ...common, source: c.high, target: c.low, crossLink: true };
  });

  return { positions, edges };
}

/** Lays out one tree with dagre, with its top-left corner at (0, 0). */
function layoutTree(tree: Tree): Map<number, Position> {
  const g = new dagre.graphlib.Graph();
  g.setGraph({ rankdir: "LR", nodesep: NODE_SEP, ranksep: RANK_SEP });
  g.setDefaultEdgeLabel(() => ({}));
  for (const id of [...tree.members].sort(byNumber)) {
    g.setNode(String(id), { width: CARD.width, height: CARD.height });
  }
  const edges = [...tree.edges].sort((p, q) => p[0] - q[0] || p[1] - q[1]);
  for (const [from, to] of edges) g.setEdge(String(from), String(to));
  dagre.layout(g);

  const corners = tree.members.map((id) => {
    const n = g.node(String(id));
    return [id, { x: n.x - CARD.width / 2, y: n.y - CARD.height / 2 }] as const;
  });
  const minX = Math.min(...corners.map(([, p]) => p.x));
  const minY = Math.min(...corners.map(([, p]) => p.y));
  return new Map(corners.map(([id, p]) => [id, { x: p.x - minX, y: p.y - minY }]));
}

function byNumber(a: number, b: number): number {
  return a - b;
}
