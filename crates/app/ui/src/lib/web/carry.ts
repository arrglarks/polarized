/** Lays a chain that moves as a whole down at its new connection (#688 D11). */
import type { Point } from "../picture";
import { findRoom, roundOff } from "./chain";
import { untangle, type Held } from "./search";
import { CHAIN_GAP, isCrowded, tooClose, type Sheet } from "./sheet";

/** Cards that were connected before the update. */
export interface Piece {
  /** Lowest system ID first. */
  cards: number[];
  /** 1 for each of them. */
  has: Uint8Array;
}

/** A place for one card of a chain, and so for all of it. */
export interface Spot {
  card: number;
  at: Point;
  /**
   * The line of the unknown system whose place this is. What of the rest it
   * was tangled up with before isn't the chain's doing.
   */
  line?: number;
}

/** 1, or -1 to mirror left to right, and the same top to bottom. */
export type Flip = readonly [x: number, y: number];
/** The way a chain was first, then mirrored once, and only then both ways. */
const FLIPS: readonly (readonly Flip[])[] = [[[1, 1]], [[-1, 1], [1, -1]], [[-1, -1]]];
/** To rearrange a chain: tries per card and at most, and how much worse it may get for a while. */
const REARRANGE = { each: 300, most: 6000, heat: 8 };

export interface Carried {
  tries: number;
  flip: Flip;
  /** Where its shape was kept without a fault, and `null` if it had to be rearranged. */
  spot: Spot | null;
  /** Whether the move leaves a fault that wasn't there. */
  inFault: boolean;
}

/**
 * Moves `p`, whose cards are on sheet `s` where they were, to the first of
 * `rings` where it fits with its shape kept: with room, and without a fault
 * it causes. Mirrored only if it doesn't fit there as it was. If it fits
 * nowhere, or `most` tries are spent, its cards are rearranged. Keeps away
 * from the cards in `ahead`, which aren't on the sheet but still where they were.
 */
export function carry(
  s: Sheet, p: Piece, rings: readonly (readonly Spot[])[], ahead: readonly number[], most: number,
): Carried {
  const { x, y, on, hops, size } = s;
  const { cards } = p;
  const old = s.copy();
  const lay = ({ card, at }: Spot, [flipX, flipY]: Flip) => {
    for (const i of cards) {
      x[i] = at.x + flipX * (old.x[i] - old.x[card]);
      y[i] = at.y + flipY * (old.y[i] - old.y[card]);
    }
  };
  const others = p.has.reduce<number[]>((all, own, i) => (own === 0 && on[i] === 1 ? [...all, i] : all), []);
  const hasRoom = () => cards.every((i) =>
    others.every((j) => {
      const dx = x[i] - x[j], dy = y[i] - y[j];
      return hops[i * size + j] === 0 ? !tooClose(dx, dy, CHAIN_GAP) : !isCrowded(dx, dy);
    }) && ahead.every((j) => !tooClose(x[i] - x[j], y[i] - y[j], CHAIN_GAP)));

  const faultsBefore = tangled(s, p).inside;
  /** The cheapest place with a fault, to rearrange the chain from. */
  let rough: { spot: Spot; flip: Flip; cost: number } | null = null;
  let tries = 0;
  for (const ring of rings) {
    for (const flips of cards.length === 1 ? FLIPS.slice(0, 1) : FLIPS) {
      let best: typeof rough = null;
      for (const flip of flips) {
        for (const spot of ring) {
          if (tries >= most) break;
          tries++;
          lay(spot, flip);
          if (!hasRoom()) continue;
          const fits = tangled(s, p, spot.line).outside === 0;
          const cost = s.cost(cards);
          if (fits) {
            if (!best || cost < best.cost) best = { spot, flip, cost };
          } else if (!rough || cost < rough.cost) rough = { spot, flip, cost };
        }
      }
      if (!best) continue;
      lay(best.spot, best.flip);
      return { tries, flip: best.flip, spot: best.spot, inFault: false };
    }
  }

  // Changing the shape as little as possible comes first, and then drawing
  // the chain anew from its connection on.
  const faults = () => {
    const { inside, outside } = tangled(s, p);
    return inside + outside;
  };
  const search = Math.min(REARRANGE.each * cards.length, REARRANGE.most);
  let kept: { at: ReturnType<Sheet["copy"]>; faults: number; cost: number } | null = null;
  const flip = rough?.flip ?? FLIPS[0][0];
  if (rough) {
    lay(rough.spot, rough.flip);
    const held: Held = { was: p.has, ...s.copy(), most: Infinity };
    untangle(s, cards, search, REARRANGE.heat, 61, held);
    tries += search + roundOff(s, cards);
    kept = { at: s.copy(), faults: faults(), cost: s.cost(cards) };
  }
  if (!kept || kept.faults > faultsBefore) {
    for (const i of cards) on[i] = 0;
    // From the cards with a line to the rest on, each beside a neighbour.
    const queue = cards.filter((i) => s.near[i].some((j) => on[j] === 1)).slice(0, 1);
    for (const i of queue) {
      tries += findRoom(s, i);
      for (const j of s.near[i]) if (p.has[j] === 1 && !queue.includes(j)) queue.push(j);
    }
    untangle(s, cards, search, REARRANGE.heat, 62);
    tries += search + roundOff(s, cards);
    const now = { faults: faults(), cost: s.cost(cards) };
    if (kept && (now.faults - kept.faults || now.cost - kept.cost) >= 0) s.restore(kept.at);
  }
  return { tries, flip, spot: null, inFault: faults() > faultsBefore };
}

/**
 * The tangles `p` is in: those among its own cards and lines, which stay the
 * same wherever it goes, and all others. Leaves out what line `but` has to do
 * with the rest.
 */
function tangled(s: Sheet, p: Piece, but?: number): { inside: number; outside: number } {
  const { from, to, on, linesOf, size } = s;
  const ends = (l: number) => p.has[from[l]] + p.has[to[l]];
  let [inside, outside] = [0, 0];
  const own = new Set(p.cards.flatMap((i) => linesOf[i]).filter((l) => s.drawn(l)));
  for (const l of own) {
    for (let k = 0; k < from.length; k++) {
      if (k === l || (own.has(k) && k < l) || !s.drawn(k) || s.meet(l, k)) continue;
      if ((l === but || k === but) && ends(l) + ends(k) === 1) continue;
      if (!s.crosses(l, k)) continue;
      if (ends(l) + ends(k) === 4) inside++;
      else outside++;
    }
    for (let i = 0; i < size; i++) {
      if (on[i] === 0 || i === from[l] || i === to[l] || (l === but && p.has[i] === 0) || !s.hides(l, i)) continue;
      if (ends(l) + p.has[i] === 3) inside++;
      else outside++;
    }
  }
  for (let k = 0; k < from.length; k++) {
    if (own.has(k) || !s.drawn(k)) continue;
    for (const i of p.cards) if (s.hides(k, i)) outside++;
  }
  return { inside, outside };
}
