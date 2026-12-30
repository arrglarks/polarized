/**
 * What a picture remembers besides its places, for the updates that follow:
 * which connections there were, and what has gone since (#688 D6, D30).
 */
import { groupCardId, unknownCardId, type PictureLine, type Point } from "../picture";
import { compare, systemOf, type WebMap } from "./cards";
import type { UnfoldedHub } from "./hubs";

export interface Memory {
  /** The map's connections, folded away ones included, by ID: what tells a new line. */
  connections: { id: string; a: number; b: number }[];
  /** What has gone from the map. It lasts while the app runs, so it isn't saved (D6). */
  removed: {
    /** The IDs of the connections, sorted. One of these that comes back is no new line. */
    connections: string[];
    /**
     * Where each card was, and the connections a system left with. One of
     * those has to come back for it to go back there.
     */
    cards: Record<string, Point & { connections: string[] }>;
  };
  /** The unfolded hubs that were folded when last seen so, in the order they were unfolded (D15). */
  unfolded: UnfoldedHub[];
}

/** What every picture has for the next one to go on from. */
export type Remembered = Memory & {
  cards: Record<string, Point>;
  /** So that labels stay where they are. They aren't saved. */
  lines?: readonly PictureLine[];
};

/** The memory of the picture of `map` that shows `cards` and follows `previous`. */
export function remember(previous: Remembered | null, map: WebMap, cards: readonly string[]): Omit<Memory, "unfolded"> {
  const connections = map.connections.map(({ id, a, b }) => ({ id, a: Math.min(a, b), b: Math.max(a, b) }))
    .sort((p, q) => compare(p.id, q.id));
  const removed: Memory["removed"] = { connections: [], cards: {} };
  if (previous === null) return { connections, removed };

  const there = new Set(connections.map((c) => c.id));
  const ids = [...previous.removed.connections, ...previous.connections.map((c) => c.id)];
  removed.connections = [...new Set(ids)].filter((id) => !there.has(id)).sort(compare);

  const shown = new Set(cards);
  // Folded away isn't gone, nor is the folded card of a hub that is unfolded.
  const systems = new Set(map.systems.map((s) => s.id));
  const unfolded = new Set(map.unfolded.map(groupCardId));
  const unknowns = new Set(map.unknowns.map(unknownCardId));
  const isGone = (id: string) =>
    !shown.has(id) && !unknowns.has(id) && !unfolded.has(id) && !systems.has(systemOf(id) ?? NaN);
  for (const [id, was] of Object.entries(previous.removed.cards)) if (isGone(id)) removed.cards[id] = was;
  for (const [id, { x, y }] of Object.entries(previous.cards)) {
    if (!isGone(id)) continue;
    const system = systemOf(id);
    const left = previous.connections.filter((c) => c.a === system || c.b === system).map((c) => c.id);
    // Other cards have a line of their own, which comes and goes with them.
    if (system === null || left.length > 0) removed.cards[id] = { x, y, connections: left };
  }
  return { connections, removed };
}

/**
 * `removed`, and the connections `other` knows that aren't in `map`: what came
 * and went in a picture that is given up is still no new line if it comes back.
 * Its places mean nothing in another picture.
 */
export function withGone(removed: Memory["removed"], other: Memory, map: WebMap): Memory["removed"] {
  const there = new Set(map.connections.map((c) => c.id));
  const known = [...removed.connections, ...other.removed.connections, ...other.connections.map((c) => c.id)];
  return { ...removed, connections: [...new Set(known)].filter((id) => !there.has(id)).sort(compare) };
}

/** `previous` without any place: what a picture drawn from scratch still has to know. */
export function forgetPlaces(previous: Remembered): Remembered {
  return { ...previous, cards: {}, removed: { ...previous.removed, cards: {} }, unfolded: [] };
}

/** Where a card that has come back goes: exactly where it was, or `null` if what it hung on hasn't come back (D6). */
export function placeBefore(previous: Remembered, map: WebMap, card: string): Point | null {
  if (!Object.hasOwn(previous.removed.cards, card)) return null;
  const { x, y, connections } = previous.removed.cards[card];
  if (systemOf(card) !== null && !map.connections.some((c) => connections.includes(c.id))) return null;
  return { x, y };
}

/** The same for all connections between the same two systems. */
export function pairOf(c: { a: number; b: number }): string {
  return `${Math.min(c.a, c.b)}:${Math.max(c.a, c.b)}`;
}

/**
 * Whether `map` shows a connection between two systems that weren't connected
 * in `previous`: only then may cards move (R2). One that is back isn't new,
 * but unfolding a hub counts.
 */
export function hasNewLine(previous: Remembered, map: WebMap, cards: readonly string[]): boolean {
  const shown = new Set(cards);
  const connected = new Set(previous.connections.map(pairOf));
  const back = new Set(previous.removed.connections);
  return map.connections.some((c) =>
    c.a !== c.b && shown.has(String(c.a)) && shown.has(String(c.b)) && !connected.has(pairOf(c)) && !back.has(c.id)) ||
    map.dead_ends.some((d) => map.unfolded.includes(d.hub) && wasFolded(previous, d.hub));
}

/** Whether `hub`'s dead ends were under one card in `previous`. */
export function wasFolded(previous: Remembered, hub: number): boolean {
  return Object.hasOwn(previous.cards, groupCardId(hub));
}
