/**
 * Brings together what gets connected: a chain without a home moves as a whole
 * to the system it is now connected to, so that a member recognises it there
 * (#688 D11). `carry.ts` says where to and in what shape.
 */
import type { Point } from "../picture";
import { systemOf, type Chain, type WebMap } from "./cards";
import { carry, type Flip, type Piece, type Spot } from "./carry";
import { findRoom, NEAREST, RING } from "./chain";
import { pairOf, type Remembered } from "./memory";
import { foundOut } from "./place";
import { FLAT, overlap, SPAN, type Sheet } from "./sheet";

/** A chain stays where it is if its new lines are in no fault and no longer than this. */
const NEAR_ENOUGH = 500;
/** Room is looked for around an unknown system's place on a grid of so many px, out to so many steps. */
const AROUND = { step: 30, rings: 20 };

/** A new line between a card of a piece and one of the rest. */
interface Link {
  line: number;
  mine: number;
  other: number;
}

export interface Joined {
  tries: number;
  /** The cards that moved with their chain. */
  moved: ReadonlySet<number>;
  /** The systems that took an unknown system's place exactly: they have to stay there (D4). */
  fixed: ReadonlySet<number>;
  /** The cards of chains that are in a fault although they were rearranged. */
  inFault: ReadonlySet<number>;
}

/**
 * Moves the chains without a home that `map` has connected since `previous`.
 * On sheet `s` are the cards that were there, where they were, and those of
 * the new ones in `given`, which have a place that is theirs. A chain drawn
 * back together by an undo isn't newly connected (D6). Of the other new cards
 * it puts those on the sheet that two parts of a chain are connected through.
 * Where to look for a place, it takes at most `most` tries.
 */
export function join(
  s: Sheet, ids: readonly string[], chains: readonly Chain[], map: WebMap, previous: Remembered,
  given: ReadonlySet<number>, most: number,
): Joined {
  const { x, y, on, from, to, near, linesOf } = s;
  const index = new Map(ids.map((id, i) => [id, i]));
  const homes = new Set(map.homes.map(String));
  const found = foundOut(map, previous).filter((f) => index.has(f.system) && index.has(f.owner));
  const wasThere = linesBefore(s, ids, map, previous);

  let tries = 0;
  const moved = new Set<number>();
  const fixed = new Set<number>();
  const inFault = new Set<number>();
  /** How the cards that moved were mirrored: an unknown system beside one was, too. */
  const flips = new Map<number, Flip>();

  /** The lines from `p` to other cards on the sheet. */
  const linksOf = (p: Piece): Link[] => p.cards.flatMap((mine) => linesOf[mine].flatMap((line) => {
    const other = from[line] === mine ? to[line] : from[line];
    return p.has[other] === 0 && on[other] === 1 ? [{ line, mine, other }] : [];
  }));

  /** Where to try a piece connected by `links`, the best places first. */
  const ringsFor = (links: readonly Link[]): Spot[][] => {
    for (const f of found) {
      const [card, owner] = [index.get(f.system)!, index.get(f.owner)!];
      const link = links.find((l) => l.mine === card && l.other === owner);
      if (!link) continue;
      const [was, beside] = [previous.cards[f.unknown], previous.cards[f.owner]];
      const [flipX, flipY] = flips.get(owner) ?? [1, 1];
      const at = { x: x[owner] + flipX * (was.x - beside.x), y: y[owner] + flipY * (was.y - beside.y) };
      const rings: Spot[][] = Array.from({ length: AROUND.rings + 1 }, () => []);
      rings[0].push({ card, at, line: link.line });
      for (let i = -AROUND.rings; i <= AROUND.rings; i++) {
        for (let j = -AROUND.rings; j <= AROUND.rings; j++) {
          const far = Math.ceil(Math.sqrt(i * i + j * j));
          if (far > 0 && far <= AROUND.rings) {
            rings[far].push({ card, at: { x: at.x + i * AROUND.step, y: at.y + j * AROUND.step } });
          }
        }
      }
      return [...rings, ...ringsAround(links)];
    }
    return ringsAround(links);
  };
  const ringsAround = (links: readonly Link[]): Spot[][] =>
    NEAREST.map((far) => links.flatMap(({ mine, other }) => RING.map(([dx, dy]) =>
      ({ card: mine, at: rounded(x[other] + dx * far * SPAN, y[other] + (dy * far * SPAN) / FLAT) }))));

  /**
   * The cards that hung together with card `first` before. `size` counts them,
   * and an unknown system that turned out to be one of another chain, too.
   */
  const pieceFrom = (first: number): Piece & { size: number } => {
    const has = new Uint8Array(s.size);
    const cards = [first];
    has[first] = 1;
    const add = (i: number) => {
      if (has[i] === 1) return;
      has[i] = 1;
      cards.push(i);
    };
    let size = 0;
    for (const i of cards) {
      size++;
      for (const l of linesOf[i]) if (wasThere[l] === 1) add(from[l] === i ? to[l] : from[l]);
      for (const f of found) {
        const [system, owner] = [index.get(f.system)!, index.get(f.owner)!];
        // One in `given` has taken the unknown system's place and belongs to its owner.
        if (given.has(system)) {
          if (i === owner) add(system);
          if (i === system) add(owner);
        } else if (i === owner) size++;
      }
    }
    return { cards: cards.sort((p, q) => p - q), has, size };
  };

  let start = 0;
  for (const chain of chains) {
    const pieces: ReturnType<typeof pieceFrom>[] = [];
    const end = start + chain.cards.length;
    for (let i = start; i < end; i++) {
      if (on[i] === 1 && !pieces.some((p) => p.has[i] === 1)) pieces.push(pieceFrom(i));
    }
    start = end;
    if (pieces.length < 2) continue;
    // What is back, but not in its place, or comes out from under a card moves along with the rest.
    for (const { cards } of pieces) {
      const isNext = (i: number) => on[i] === 0 && near[i].some((j) => on[j] === 1);
      for (let i = cards.find(isNext); i !== undefined; i = cards.find(isNext)) tries += findRoom(s, i);
    }
    const isAtHome = (p: Piece) => p.cards.some((i) => homes.has(ids[i]));
    // Those with a home stay, or else the one with the most cards, and on a
    // tie the one with the lowest system ID. The others come one by one.
    pieces.sort((p, q) => q.size - p.size || p.cards[0] - q.cards[0]);
    const waiting = pieces.some(isAtHome) ? pieces.filter((p) => !isAtHome(p)) : pieces.slice(1);
    const arrived: number[] = [];
    for (const p of waiting) for (const i of p.cards) on[i] = 0;

    while (waiting.length > 0) {
      const next = waiting.findIndex((p) => linksOf(p).length > 0);
      if (next === -1) {
        const i = onTheWay(s, waiting);
        tries += findRoom(s, i);
        arrived.push(i);
        continue;
      }
      const [p] = waiting.splice(next, 1);
      const links = linksOf(p);
      for (const i of p.cards) on[i] = 1;
      // It stays if it can.
      const isFine = ({ line }: Link) => {
        const dx = x[from[line]] - x[to[line]], dy = y[from[line]] - y[to[line]];
        return dx * dx + dy * dy <= NEAR_ENOUGH * NEAR_ENOUGH && s.faultsOf(line) === 0;
      };
      const isTaken = (i: number) => arrived.some((j) => overlap(x[i] - x[j], y[i] - y[j]));
      if (links.every(isFine) && !p.cards.some(isTaken)) continue;

      const carried = carry(s, p, ringsFor(links), waiting.flatMap((w) => w.cards), Math.max(0, most - tries));
      tries += carried.tries;
      if (carried.spot?.line !== undefined) fixed.add(carried.spot.card);
      for (const i of p.cards) {
        moved.add(i);
        arrived.push(i);
        flips.set(i, carried.flip);
        if (carried.inFault) inFault.add(i);
      }
    }
  }
  return { tries, moved, fixed, inFault };
}

/** For each line on `s`, 1 if it isn't new: its systems were connected before, or an undo has brought it back. */
function linesBefore(s: Sheet, ids: readonly string[], map: WebMap, previous: Remembered): Uint8Array {
  const back = new Set(previous.removed.connections);
  const pairs = new Set(previous.connections.map(pairOf));
  for (const c of map.connections) if (back.has(c.id)) pairs.add(pairOf(c));
  return Uint8Array.from(s.from, (a, l) => {
    const [p, q] = [systemOf(ids[a]), systemOf(ids[s.to[l]])];
    // Unknown systems and folded cards come and go with what they hang on.
    return p === null || q === null || pairs.has(pairOf({ a: p, b: q })) ? 1 : 0;
  });
}

/** The next card to place so that one of `waiting` will be connected to a card on the sheet. */
function onTheWay(s: Sheet, waiting: readonly Piece[]): number {
  const waits = (i: number) => waiting.some((p) => p.has[i] === 1);
  /** The first card that isn't on the sheet on the way to each card. */
  const first = new Map<number, number>();
  const queue = s.near.flatMap((_, i) => (s.on[i] === 1 ? [i] : []));
  for (const i of queue) {
    for (const next of s.near[i]) {
      if (s.on[next] === 1 || first.has(next)) continue;
      if (waits(next)) return first.get(i)!;
      first.set(next, first.get(i) ?? next);
      queue.push(next);
    }
  }
  throw new Error("nothing leads to the rest of the chain");
}

const rounded = (x: number, y: number): Point => ({ x: Math.round(x), y: Math.round(y) });
