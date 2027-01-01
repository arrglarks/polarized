/**
 * Where the tree puts each card (GLOSSARY "Tree", #17).
 *
 * Worked out from the map and the tree direction alone and never stored, so
 * every member with the same tree direction sees the same picture. Left to
 * right:
 *
 * - Each home's chain is a tree, laid out left to right by dagre and stacked
 *   top to bottom in the order of the home list.
 * - The tree is a breadth-first spanning tree from the home that visits
 *   neighbours in system-ID order, so the first route by system ID wins. Any
 *   other connection is a cross-link and doesn't affect positions.
 * - Collapsed connections count like open ones, so collapsing a hole doesn't
 *   make the chain jump.
 * - Each unknown system is a leaf child of its system, laid out like a system
 *   card (#102). A single system with unknown systems is a small tree.
 * - What no home reaches goes below the homes' chains, those that something
 *   is pinned in first: chains with a pin, single pinned systems, other
 *   chains, other single systems (#745 D43). So a chain that shows only while
 *   a character is there moves no home and nothing pinned. Each of the four is
 *   in the order of the lowest system IDs, chains as their own small trees and
 *   single systems in rows.
 * - Everything is sorted by system ID (and unknown systems by sig ID) before
 *   dagre runs, so input order never matters.
 *
 * Top to bottom (#447) is the same with the axes swapped: homes on top, each
 * step from them a new row, chains side by side in the same order, and single
 * systems in columns.
 */
import dagre from "@dagrejs/dagre";
import { CARD, unknownKey, type Point, type UnknownRef } from "./picture";

/** The way chains grow from their home (GLOSSARY "Tree direction"). */
export type TreeDirection = "left-to-right" | "top-to-bottom";

export interface LayoutInput {
  /** Home systems in the map's home-list order. */
  homes: number[];
  /** A card with a hub's folded dead ends is one too, with those in `folded`. */
  systems: { id: number; pinned?: boolean; folded?: readonly number[] }[];
  connections: { id: string; a: number; b: number; collapsed: boolean }[];
  /** Unknown systems; those of a system not in `systems` are left out. */
  unknowns: UnknownRef[];
}

export interface LaidEdge {
  id: string;
  /** The end nearer the home (or, for a cross-link, further left; top to
   * bottom, further up, or further left when level). */
  source: number;
  target: number;
  collapsed: boolean;
  /** Not part of the tree: it closes a loop or joins two chains. */
  crossLink: boolean;
}

export interface Layout {
  /** Top-left corner of each system's card. */
  positions: Record<number, Point>;
  /** Top-left corner of each unknown system's card, by [`unknownKey`]. */
  unknowns: Record<string, Point>;
  /** Every connection between two shown systems, ordered by their IDs, and those
   * between the same two by connection ID. */
  edges: LaidEdge[];
}

/** Between single systems, and between siblings left to right. */
const NODE_SEP = 14;
/**
 * dagre's settings for each direction. The gap between ranks (columns, or
 * rows top to bottom) is wide enough for a connection's label. Top to
 * bottom, a label is above its lower card (`tree.ts`) and may be wider than
 * it (`LABEL_BOX`), so siblings are far enough apart for two side by side.
 */
const DAGRE = {
  "left-to-right": { rankdir: "LR", nodesep: NODE_SEP, ranksep: 150 },
  "top-to-bottom": { rankdir: "TB", nodesep: 28, ranksep: 100 },
} as const;
/** Gap between chains, and before and after single systems. */
const GROUP_GAP = 40;
/** Single systems per row (or column). */
const ROW_LENGTH = 6;

interface Tree {
  members: number[];
  edges: [number, number][];
  /** The members' unknown systems, sorted. */
  leaves: UnknownRef[];
}

export function layout(
  input: LayoutInput,
  direction: TreeDirection = "left-to-right",
): Layout {
  const down = direction === "top-to-bottom";
  const ids = [...new Set(input.systems.map((s) => s.id))].sort(byNumber);
  const shown = new Set(ids);
  const connections = input.connections
    .filter((c) => c.a !== c.b && shown.has(c.a) && shown.has(c.b))
    .map((c) => ({ ...c, low: Math.min(c.a, c.b), high: Math.max(c.a, c.b) }))
    .sort((p, q) => p.low - q.low || p.high - q.high || compare(p.id, q.id));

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
    const tree: Tree = { members: [root], edges: [], leaves: [] };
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

  // Each tree's unknown systems hang off their own systems.
  const unknowns = input.unknowns
    .filter((u) => shown.has(u.system))
    .sort((p, q) => p.system - q.system || compare(p.sig_id, q.sig_id));
  const withLeaves = (tree: Tree): Tree => {
    const members = new Set(tree.members);
    return { ...tree, leaves: unknowns.filter((u) => members.has(u.system)) };
  };

  const chains = [...homes].map(spanningTree).map(withLeaves);
  const folded = new Map(input.systems.flatMap((s) => (s.folded ? [[s.id, s.folded] as const] : [])));
  const others: Tree[] = [];
  for (const id of ids) {
    // A card with folded dead ends comes with its hub's chain.
    if (!visited.has(id) && !folded.has(id)) others.push(withLeaves(spanningTree(id)));
  }
  // Folded systems count, so that a chain stays where it is when a character
  // in a dead end takes it out of its group.
  const lowest = (t: Tree) => Math.min(...t.members.flatMap((id) => folded.get(id) ?? [id]));
  others.sort((p, q) => lowest(p) - lowest(q));
  const isSingle = (t: Tree) => t.members.length === 1 && t.leaves.length === 0;

  const positions: Record<number, Point> = {};
  const unknownPositions: Record<string, Point> = {};
  // Trees go one after another across the direction they grow in: `offset`
  // is where the next one starts, down the map or, top to bottom, along it.
  let offset = 0;
  const past = (by: number, p: Point): Point =>
    down ? { x: p.x + by, y: p.y } : { x: p.x, y: p.y + by };
  const placeChain = (tree: Tree) => {
    const placed = layoutTree(tree, direction);
    let size = 0;
    const put = (p: Point): Point => {
      size = Math.max(size, down ? p.x + CARD.width : p.y + CARD.height);
      return past(offset, p);
    };
    for (const [id, p] of placed.systems) positions[id] = put(p);
    for (const [key, p] of placed.unknowns) unknownPositions[key] = put(p);
    offset += size + GROUP_GAP;
  };
  const placeSingles = (trees: Tree[]) => {
    if (trees.length === 0) return;
    trees.forEach(({ members: [id] }, i) => {
      const [along, row] = [i % ROW_LENGTH, Math.floor(i / ROW_LENGTH)];
      const [column, line] = down ? [row, along] : [along, row];
      positions[id] = past(offset, {
        x: column * (CARD.width + NODE_SEP),
        y: line * (CARD.height + NODE_SEP),
      });
    });
    const rows = Math.ceil(trees.length / ROW_LENGTH);
    offset += rows * ((down ? CARD.width : CARD.height) + NODE_SEP) - NODE_SEP + GROUP_GAP;
  };
  chains.forEach(placeChain);
  const pins = new Set(input.systems.filter((s) => s.pinned).map((s) => s.id));
  const hasPin = (t: Tree) => t.members.some((id) => pins.has(id));
  for (const group of [others.filter(hasPin), others.filter((t) => !hasPin(t))]) {
    group.filter((t) => !isSingle(t)).forEach(placeChain);
    placeSingles(group.filter(isSingle));
  }

  const edges = connections.map((c): LaidEdge => {
    const common = { id: c.id, collapsed: c.collapsed };
    if (parent.get(c.high) === c.low) {
      return { ...common, source: c.low, target: c.high, crossLink: false };
    }
    if (parent.get(c.low) === c.high) {
      return { ...common, source: c.high, target: c.low, crossLink: false };
    }
    const [p, q] = [positions[c.low], positions[c.high]];
    const lowFirst = down
      ? p.y < q.y || (p.y === q.y && p.x <= q.x)
      : p.x < q.x || (p.x === q.x && p.y <= q.y);
    return lowFirst
      ? { ...common, source: c.low, target: c.high, crossLink: true }
      : { ...common, source: c.high, target: c.low, crossLink: true };
  });

  return { positions, unknowns: unknownPositions, edges };
}

/**
 * Lays out one tree with dagre, with its top-left corner at (0, 0): its
 * systems by ID, and its unknown systems by key.
 */
function layoutTree(tree: Tree, direction: TreeDirection): {
  systems: Map<number, Point>;
  unknowns: Map<string, Point>;
} {
  const g = new dagre.graphlib.Graph();
  g.setGraph({ ...DAGRE[direction] });
  g.setDefaultEdgeLabel(() => ({}));
  // A new label per node: dagre writes each node's position into it.
  const card = () => ({ width: CARD.width, height: CARD.height });
  // Unknown systems' node names can't clash with a system ID's.
  const leafNode = (u: UnknownRef) => `?${unknownKey(u)}`;
  for (const id of [...tree.members].sort(byNumber)) g.setNode(String(id), card());
  for (const u of tree.leaves) g.setNode(leafNode(u), card());
  const edges = [...tree.edges].sort((p, q) => p[0] - q[0] || p[1] - q[1]);
  for (const [from, to] of edges) g.setEdge(String(from), String(to));
  for (const u of tree.leaves) g.setEdge(String(u.system), leafNode(u));
  dagre.layout(g);

  const corner = (name: string): Point => {
    const n = g.node(name);
    return { x: n.x - CARD.width / 2, y: n.y - CARD.height / 2 };
  };
  const systems = tree.members.map((id) => [id, corner(String(id))] as const);
  const leaves = tree.leaves.map((u) => [unknownKey(u), corner(leafNode(u))] as const);
  const all = [...systems, ...leaves].map(([, p]) => p);
  const minX = Math.min(...all.map((p) => p.x));
  const minY = Math.min(...all.map((p) => p.y));
  const shift = (p: Point) => ({ x: p.x - minX, y: p.y - minY });
  return {
    systems: new Map(systems.map(([id, p]) => [id, shift(p)])),
    unknowns: new Map(leaves.map(([key, p]) => [key, shift(p)])),
  };
}

function compare(a: string, b: string): number {
  return a < b ? -1 : a > b ? 1 : 0;
}

function byNumber(a: number, b: number): number {
  return a - b;
}
