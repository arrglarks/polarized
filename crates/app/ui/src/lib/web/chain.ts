/** Draws one chain from scratch, on a sheet of its own (#688 D1). */
import type { Point } from "../picture";
import type { Chain } from "./cards";
import { random, relax, unknot, untangle } from "./search";
import { FLAT, SPAN, Sheet } from "./sheet";

export interface DrawnChain {
  /** Middle of each card, in the order of `Chain.cards`, in whole pixels. */
  middles: Point[];
  tries: number;
}

/** Goes at the loops of a chain, and how many of the best are worked out further. */
const STARTS = 12;
const FINALS = 2;
/** How much larger the loops are drawn while the rest is added, to make room for it. */
const BLOWN_UP = 3;
/** Goes at the whole chain while something is wrong: a long one, then short ones. */
const ROUNDS = 5;
/** How much worse a picture may get for a while, at first: for the loops, and for the whole chain. */
const HEAT = { loops: 6, whole: 20 };

/** Works on `chain` with at most `most` tries. */
export function drawChain(chain: Chain, most: number): DrawnChain {
  const s = new Sheet(chain);
  const all = chain.cards.map((_, i) => i);
  const root = chain.home === null ? 0 : chain.cards.indexOf(chain.home);
  s.on[root] = 1;
  if (all.length === 1) return { middles: [{ x: 0, y: 0 }], tries: 0 };

  // Finding room for a card beside its neighbour takes 64 tries, for each
  // card at most twice: when it is added, and to clear an overlap at the end.
  let tries = 0;
  const spare = most - 2 * NEAREST.length * RING.length * all.length;
  /** At most `share` of what the search may take, and no more than is left of it. */
  const upTo = (wanted: number, share: number) =>
    Math.max(0, Math.min(wanted, Math.floor(spare * share), spare - tries));
  const run = (cards: readonly number[], wanted: number, share: number, heat: number, seed: number) => {
    const n = upTo(wanted, share);
    untangle(s, cards, n, heat, seed);
    tries += n;
  };

  /** The best of several goes. */
  let least = Infinity;
  let best = s.copy();
  const judge = (cards: readonly number[]) => {
    const cost = s.cost(cards);
    if (cost < least) [least, best] = [cost, s.copy()];
  };

  // Loops first, without the branches that end somewhere: they decide what
  // crosses, and they are few cards, so that many goes are cheap.
  const loops = inLoops(s);
  if (loops.length > 0) {
    s.on.fill(0);
    for (const i of loops) s.on[i] = 1;
    const r = random(5);
    const starts = Array.from({ length: STARTS }, (_, n) => {
      for (const i of loops) [s.x[i], s.y[i]] = [(r() - 0.5) * 4 * SPAN, (r() - 0.5) * 4 * SPAN];
      relax(s, loops, 150);
      tries += unknot(s, loops, upTo(3000, 0.015), 20 + n);
      return { cost: s.cost(loops), at: s.copy() };
    });
    starts.sort((p, q) => p.cost - q.cost);
    for (const [n, { at }] of starts.slice(0, FINALS).entries()) {
      s.restore(at);
      run(loops, 400 * loops.length, 0.08, HEAT.loops, 3 + n);
      judge(loops);
    }
    s.restore(best);
  }

  // The branches rarely cross anything if they have plenty of room. What the
  // search then does is mostly pulling everything together again.
  for (const i of loops) [s.x[i], s.y[i]] = [s.x[i] * BLOWN_UP, s.y[i] * BLOWN_UP];
  for (const i of outward(s)) tries += findRoom(s, i);

  least = Infinity;
  for (let n = 0; n < ROUNDS && (n === 0 || !faultless(s)); n++) {
    if (s.tangles().some((t) => t.crossing)) tries += unknot(s, all, upTo(6000, 0.05), 40 + n);
    if (n === 0) run(all, 300 * all.length, 0.2, HEAT.whole, 11);
    else run(all, 100 * all.length, 0.1, HEAT.whole, 11 + n);
    judge(all);
    s.restore(best);
  }

  for (const i of all) [s.x[i], s.y[i]] = [Math.round(s.x[i]), Math.round(s.y[i])];
  // Whatever the search left, no two cards may overlap (R7).
  for (const i of all) if (i !== root && s.overlaps(i)) tries += findRoom(s, i);
  return { middles: all.map((i) => ({ x: s.x[i], y: s.y[i] })), tries };
}

const faultless = (s: Sheet) => s.tangles().length === 0 && !s.near.some((_, i) => s.overlaps(i));

/** The cards that are in a loop, or on the way from one loop to another. */
function inLoops(s: Sheet): number[] {
  const left = s.near.map((near) => near.length);
  const ends = left.flatMap((n, i) => (n === 1 ? [i] : []));
  for (const i of ends) {
    left[i] = 0;
    for (const next of s.near[i]) if (left[next] > 0 && --left[next] === 1) ends.push(next);
  }
  return left.flatMap((n, i) => (n > 0 ? [i] : []));
}

/** The cards that aren't on the sheet yet, those nearest to one that is first. Leaves out chains with no card on it. */
export function outward(s: Sheet): number[] {
  const there = s.near.flatMap((_, i) => (s.on[i] === 1 ? [i] : []));
  const seen = new Set(there);
  for (const i of seen) for (const next of s.near[i]) seen.add(next);
  return [...seen].slice(there.length);
}

/** Directions around a card. */
export const RING = [[1, 0], [0.924, 0.383], [0.707, 0.707], [0.383, 0.924]]
  .flatMap(([a, b]) => [[a, b], [-b, a], [-a, -b], [b, -a]]);
/** How far out room is looked for first, in `SPAN`s. */
export const NEAREST = [1, 1.5, 2.2, 3];

/**
 * Puts card `i` where it does least harm around a neighbour, but never on
 * another card or too near another chain: without room there it goes further
 * out (D5, D8). Says how many tries it took.
 */
export function findRoom(s: Sheet, i: number): number {
  const from = s.near[i].find((next) => s.on[next] === 1)!;
  s.on[i] = 1;
  let [least, bestX, bestY] = [Infinity, 0, 0];
  let tries = 0;
  for (let n = 0; n < NEAREST.length || least === Infinity; n++) {
    const far = SPAN * (NEAREST[n] ?? n);
    for (const [dx, dy] of RING) {
      s.x[i] = Math.round(s.x[from] + dx * far);
      s.y[i] = Math.round(s.y[from] + (dy * far) / FLAT);
      tries++;
      const cost = s.cost([i], least);
      if (cost < least && !s.overlaps(i)) [least, bestX, bestY] = [cost, s.x[i], s.y[i]];
    }
  }
  [s.x[i], s.y[i]] = [bestX, bestY];
  return tries;
}

/**
 * Puts `cards` on whole pixels, and finds new room for one that then is too
 * near another. Says how many tries that took.
 */
export function roundOff(s: Sheet, cards: readonly number[]): number {
  for (const i of cards) [s.x[i], s.y[i]] = [Math.round(s.x[i]), Math.round(s.y[i])];
  let tries = 0;
  for (const i of cards) if (s.overlaps(i)) tries += findRoom(s, i);
  return tries;
}
