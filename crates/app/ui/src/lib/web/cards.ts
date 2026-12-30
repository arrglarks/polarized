/** The cards the web places and the lines between them, whatever they stand for. */
import { groupCardId, systemCardId, unknownCardId, type UnknownRef } from "../picture";

/** The map as shown: a `MapView` without what has expired, and the hubs unfolded on this screen. */
export interface WebMap {
  /** In the map's home-list order. */
  homes: readonly number[];
  systems: readonly { id: number }[];
  connections: readonly Connection[];
  unknowns: readonly UnknownRef[];
  /** Every hub's dead ends, folded or not. */
  dead_ends: readonly { hub: number; systems: readonly number[] }[];
  unfolded: readonly number[];
}

/** A connection, with the signature it claims at each end (D4), if any. */
export interface Connection {
  id: string;
  a: number;
  b: number;
  /**
   * In ms. Added again after it was removed, a connection has its old ID but is
   * a new hole, first seen at another time (ADR 0011). Hand-made maps leave it
   * out: there the same ID is the same hole.
   */
  first_seen?: number;
  a_wormhole: { sig_id: string | null };
  b_wormhole: { sig_id: string | null };
}

/** A connected set of cards: a chain, or a single system. */
export interface Chain {
  /**
   * The cards' IDs, which are Svelte Flow's node IDs too: a system's ID,
   * `unknown:<system>/<sig ID>`, or `group:<hub>` for folded dead ends.
   * Systems come first, by ID, so that `cards[0]` is the lowest.
   */
  cards: string[];
  /** Its first home in the order of the home list, if it has one. */
  home: string | null;
  lines: Pair[];
}

/** Two cards with a line between them, or several. */
export interface Pair {
  a: string;
  b: string;
  /**
   * The IDs of those lines, sorted (D19): of the connections between two
   * systems, or that of the unknown system's or folded dead ends' card.
   */
  ids: string[];
}

/**
 * The chains and single systems of `map`, in the order they are drawn from
 * scratch (#688 D7, D12): those with a home in the order of the home list,
 * then the others, largest first and then by lowest system ID. That leaves
 * the single systems last, by ID. Doesn't depend on what order the map lists
 * its systems and connections in.
 */
export function chainsOf(map: WebMap): Chain[] {
  const folded = map.dead_ends.filter((d) => !map.unfolded.includes(d.hub));
  const hidden = new Set(folded.flatMap((d) => d.systems));
  const systems = [...new Set(map.systems.map((s) => s.id))].filter((id) => !hidden.has(id));
  const shown = new Set(systems);

  const lines = new Map<string, Pair>();
  const cards = systems.sort((p, q) => p - q).map(systemCardId);
  const connect = (a: string, b: string, id: string) => {
    const key = `${a} ${b}`;
    const line = lines.get(key);
    if (line) line.ids.push(id);
    else lines.set(key, { a, b, ids: [id] });
  };
  for (const c of [...map.connections].sort((p, q) => low(p) - low(q) || high(p) - high(q) || compare(p.id, q.id))) {
    if (c.a !== c.b && shown.has(c.a) && shown.has(c.b)) connect(systemCardId(low(c)), systemCardId(high(c)), c.id);
  }
  for (const { hub } of [...folded].sort((p, q) => p.hub - q.hub)) {
    if (!shown.has(hub)) continue;
    const group = groupCardId(hub);
    cards.push(group);
    connect(systemCardId(hub), group, group);
  }
  const unknowns = map.unknowns.filter((u) => shown.has(u.system));
  for (const u of unknowns.sort((p, q) => p.system - q.system || compare(p.sig_id, q.sig_id))) {
    const unknown = unknownCardId(u);
    cards.push(unknown);
    connect(systemCardId(u.system), unknown, unknown);
  }

  const near = new Map<string, string[]>(cards.map((id) => [id, []]));
  for (const { a, b } of lines.values()) {
    near.get(a)!.push(b);
    near.get(b)!.push(a);
  }
  const chainOf = new Map<string, number>();
  const homes = map.homes.map(systemCardId).filter((id) => near.has(id));
  const chains: Chain[] = [];
  for (const first of [...homes, ...cards]) {
    if (chainOf.has(first)) continue;
    const home = homes.includes(first) ? first : null;
    const members = [first];
    chainOf.set(first, chains.length);
    for (const id of members) {
      for (const next of near.get(id)!) {
        if (chainOf.has(next)) continue;
        chainOf.set(next, chains.length);
        members.push(next);
      }
    }
    chains.push({ cards: [], home, lines: [] });
  }
  // From the sorted lists, so that nothing depends on how a chain was walked.
  for (const id of cards) chains[chainOf.get(id)!].cards.push(id);
  for (const line of lines.values()) chains[chainOf.get(line.a)!].lines.push(line);
  // Sorting is stable: chains with a home stay in the home list's order, and
  // chains equally large by lowest system ID.
  return chains.sort((p, q) =>
    (p.home === null ? 1 : 0) - (q.home === null ? 1 : 0) ||
    (p.home === null ? q.cards.length - p.cards.length : 0));
}

/** The system a system's card stands for, or `null` for any other card. */
export function systemOf(card: string): number | null {
  return /^\d+$/.test(card) ? Number(card) : null;
}

const low = (c: { a: number; b: number }) => (c.a < c.b ? c.a : c.b);
const high = (c: { a: number; b: number }) => (c.a < c.b ? c.b : c.a);

/** Sorts by code units, the same everywhere. */
export function compare(a: string, b: string): number {
  return a < b ? -1 : a > b ? 1 : 0;
}
