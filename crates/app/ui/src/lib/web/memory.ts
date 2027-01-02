/**
 * What a picture remembers besides its places, for the updates that follow:
 * which connections there were, and what has gone since (#688 D6, D30).
 */
import { groupCardId, systemCardId, unknownCardId, type PictureLine, type Point } from "../picture";
import { compare, systemOf, type WebMap } from "./cards";
import type { UnfoldedHub } from "./hubs";

/** A card that has gone from view: its place, and what tells when it goes back there. */
export interface GoneCard extends Point {
  /** The connections it left with, as `holeOf` names them. */
  connections: string[];
  /** Counts the updates that cards went with: of two cards, which went last. */
  went: number;
}

export interface Memory {
  /** The map's connections, folded away ones included, by ID: what tells a new line. */
  connections: { id: string; a: number; b: number; first_seen?: number }[];
  /** What has gone from view, removed or in a hidden chain: the map as shown doesn't tell the two apart (#745 D44). */
  gone: {
    /** The connections, as `holeOf` names them, sorted. One of these that comes back is no new line. */
    connections: string[];
    /**
     * Where each card was, and the connections a system left with. One of
     * those has to come back for it to go back there.
     */
    cards: Record<string, GoneCard>;
  };
  /** The unfolded hubs that were folded when last seen so, in the order they were unfolded (D15). */
  unfolded: UnfoldedHub[];
}

/** What every picture has for the next one to go on from. */
export type Remembered = Memory & {
  cards: Record<string, Point>;
  /** So that labels stay where they are. They aren't saved. */
  lines?: readonly PictureLine[];
  /** What the member had lines show (`Written.partsKey`). It isn't saved either. */
  partsKey?: string;
};

/**
 * What tells connection `c` from any other there ever was: its ID, and when it
 * was first seen, if that is known. An undo brings back both.
 */
function holeOf({ id, first_seen }: { id: string; first_seen?: number }): string {
  return first_seen === undefined ? id : `${id} ${first_seen}`;
}

/** Whether `c` is one of `gone`, by `holeOf`. Of a file from an older app only the ID may be known. */
function isAmong(gone: ReadonlySet<string>, c: { id: string; first_seen?: number }): boolean {
  return gone.has(c.id) || gone.has(holeOf(c));
}

/** The connections of `map` that had gone before `previous` and are back, as by an undo here or at a peer (D6). */
export function broughtBack(previous: Remembered, map: WebMap): WebMap["connections"] {
  const gone = new Set(previous.gone.connections);
  return map.connections.filter((c) => isAmong(gone, c));
}

/** The memory of the picture of `map` that shows `cards` and follows `previous`. */
export function remember(previous: Remembered | null, map: WebMap, cards: readonly string[]): Omit<Memory, "unfolded"> {
  const connections = map.connections.map(({ id, a, b, first_seen }) =>
    ({ id, a: Math.min(a, b), b: Math.max(a, b), ...(first_seen !== undefined && { first_seen }) }))
    .sort((p, q) => compare(p.id, q.id));
  const gone: Memory["gone"] = { connections: [], cards: {} };
  if (previous === null) return { connections, gone };

  gone.connections = goneFrom(map, [...previous.gone.connections, ...previous.connections.map(holeOf)]);

  const shown = new Set(cards);
  // Folded away isn't gone, nor is the folded card of a hub that is unfolded.
  const systems = new Set(map.systems.map((s) => s.id));
  const unfolded = new Set(map.unfolded.map(groupCardId));
  const unknowns = new Set(map.unknowns.map(unknownCardId));
  const isGone = (id: string) =>
    !shown.has(id) && !unknowns.has(id) && !unfolded.has(id) && !systems.has(systemOf(id) ?? NaN);
  for (const [id, was] of Object.entries(previous.gone.cards)) if (isGone(id)) gone.cards[id] = was;
  const went = 1 + Object.values(previous.gone.cards).reduce((last, was) => Math.max(last, was.went), 0);
  for (const [id, { x, y }] of Object.entries(previous.cards)) {
    if (!isGone(id)) continue;
    const system = systemOf(id);
    const left = previous.connections.filter((c) => c.a === system || c.b === system).map(holeOf);
    // Other cards have a line of their own, which comes and goes with them.
    if (system === null || left.length > 0) gone.cards[id] = { x, y, connections: left, went };
  }
  return { connections, gone };
}

/**
 * `gone`, and the connections `other` knows that aren't in `map`: what came
 * and went in a picture that is given up is still no new line if it comes back.
 * Its places mean nothing in another picture.
 */
export function withGone(gone: Memory["gone"], other: Memory, map: WebMap): Memory["gone"] {
  const known = [...gone.connections, ...other.gone.connections, ...other.connections.map(holeOf)];
  return { ...gone, connections: goneFrom(map, known) };
}

/** Those of the connections `known`, by `holeOf`, that aren't in `map`, each once and sorted. */
function goneFrom(map: WebMap, known: readonly string[]): string[] {
  const there = new Set(map.connections.flatMap((c) => [c.id, holeOf(c)]));
  return [...new Set(known)].filter((hole) => !there.has(hole)).sort(compare);
}

/** `previous` without any place: what a picture drawn from scratch still has to know. */
export function forgetPlaces(previous: Remembered): Remembered {
  return { ...previous, cards: {}, gone: { ...previous.gone, cards: {} }, unfolded: [] };
}

/** Where a card that has come back goes: exactly where it was, or `null` if what it hung on hasn't come back (D6). */
export function placeBefore(previous: Remembered, map: WebMap, card: string): Point | null {
  if (!Object.hasOwn(previous.gone.cards, card)) return null;
  const { x, y, connections } = previous.gone.cards[card];
  const left = new Set(connections);
  if (systemOf(card) !== null && !map.connections.some((c) => isAmong(left, c))) return null;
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
  const back = new Set(broughtBack(previous, map));
  return map.connections.some((c) =>
    c.a !== c.b && shown.has(systemCardId(c.a)) && shown.has(systemCardId(c.b)) && !connected.has(pairOf(c)) && !back.has(c)) ||
    map.dead_ends.some((d) => map.unfolded.includes(d.hub) && wasFolded(previous, d.hub));
}

/** Whether `hub`'s dead ends were under one card in `previous`. */
export function wasFolded(previous: Remembered, hub: number): boolean {
  return Object.hasOwn(previous.cards, groupCardId(hub));
}
