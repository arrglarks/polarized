// PROTOTYPE (#227), throwaway: what each variant changes in the map view.
import type { ConnectionLine, MapView, SystemCard } from "../lib/bindings";
import type { MapEdge, MapNode } from "../lib/flow";
import { HUBS, sourceOf, variant } from "./eveScout";

/** Systems on the map only through imports: every connection imported. */
export function importOnly(view: MapView): Set<number> {
  const out = new Set<number>();
  for (const s of view.systems) {
    if (s.home || s.pinned) continue;
    const lines = view.connections.filter((c) => c.a === s.id || c.b === s.id);
    // Hubs never count: they carry the EVE-Scout badge and stay bright.
    if (HUBS.has(s.id)) continue;
    if (lines.length > 0 && lines.every((c) => sourceOf(c) !== null)) out.add(s.id);
  }
  return out;
}

export type Group = {
  hub: number;
  members: SystemCard[];
  counts: Record<string, number>;
};

/** The fake card id of `hub`'s group. */
export const groupId = (hub: number) => -hub;

function kind(cls: string | null): string {
  if (cls === "HS" || cls === "LS" || cls === "NS") return cls;
  return "WH";
}

/**
 * Variant B: each hub's leaves (import-only systems whose one connection
 * goes to that hub) folded into one group card, unless the hub is in
 * `expanded`.
 */
export function folded(
  view: MapView,
  expanded: Set<number>,
): { view: MapView; groups: Map<number, Group> } {
  const groups = new Map<number, Group>();
  if (variant !== "B") return { view, groups };
  const only = importOnly(view);
  const leafOf = new Map<number, number>();
  for (const id of only) {
    const lines = view.connections.filter((c) => c.a === id || c.b === id);
    if (lines.length !== 1) continue;
    const other = lines[0].a === id ? lines[0].b : lines[0].a;
    if (HUBS.has(other)) leafOf.set(id, other);
  }
  for (const [id, hub] of leafOf) {
    if (!groups.has(hub)) groups.set(hub, { hub, members: [], counts: {} });
    const g = groups.get(hub)!;
    const card = view.systems.find((s) => s.id === id)!;
    g.members.push(card);
    g.counts[kind(card.class)] = (g.counts[kind(card.class)] ?? 0) + 1;
  }
  const hidden = new Set(
    [...leafOf].filter(([, hub]) => !expanded.has(hub)).map(([id]) => id),
  );
  const systems = view.systems.filter((s) => !hidden.has(s.id));
  const connections = view.connections.filter(
    (c) => !hidden.has(c.a) && !hidden.has(c.b),
  );
  for (const g of groups.values()) {
    if (expanded.has(g.hub)) continue;
    const gid = groupId(g.hub);
    systems.push({
      ...g.members[0],
      id: gid,
      name: `${g.members.length} more`,
      class: null,
      region: Object.entries(g.counts).map(([k, v]) => `${v} ${k}`).join(" · "),
      home: false,
      pinned: false,
      label: null,
      signatures: [],
    });
    connections.push({
      id: `group:${g.hub}`,
      a: gid,
      b: g.hub,
      collapsed: false,
      a_wormhole: { ...g.members[0], system: gid } as never,
      b_wormhole: { system: g.hub } as never,
      first_seen: 0,
      reported: { eol: null, mass: null, collapsed: null },
      estimate: null,
      size: null,
    } as ConnectionLine);
  }
  return { view: { ...view, systems, connections }, groups };
}

/** Classes on nodes and edges: `imported`, `import-only`, `hub`, `group`. */
export function marked(
  view: MapView,
  nodes: MapNode[],
  edges: MapEdge[],
  selected: number | null,
): { nodes: MapNode[]; edges: MapEdge[] } {
  const only = importOnly(view);
  const byId = new Map(view.connections.map((c) => [c.id, c]));
  const neighbours = (id: number) =>
    new Set(
      view.connections
        .filter((c) => c.a === id || c.b === id)
        .map((c) => (c.a === id ? c.b : c.a)),
    );
  const add = (cls: unknown, more: string[]) =>
    [String(cls ?? ""), ...more].filter((c) => c !== "").join(" ");
  return {
    nodes: nodes.map((n) => {
      if (n.type !== "system") return n;
      const id = n.data.card.id;
      const more = [];
      if (only.has(id)) more.push("import-only");
      if (HUBS.has(id)) more.push("hub");
      if (id < 0) more.push("group");
      if (selected !== null && neighbours(id).has(selected)) more.push("near-selected");
      return { ...n, class: add(n.class, more) };
    }),
    edges: edges.map((e) => {
      const line = byId.get(e.id);
      const more = [];
      if (line && sourceOf(line)) more.push("imported");
      if (e.id.startsWith("group:")) more.push("group-line");
      const ends = line ?? null;
      if (ends && selected !== null && (ends.a === selected || ends.b === selected))
        more.push("near-selected");
      return { ...e, class: add(e.class, more) };
    }),
  };
}

export function agoShort(ms: number, now: number): string {
  const m = Math.max(0, Math.round((now - ms) / 60_000));
  return m < 1 ? "just now" : `${m} min ago`;
}
