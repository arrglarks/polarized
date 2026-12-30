/**
 * Looks for better places for the cards on a sheet by trying many moves
 * (#688 D1). Work is counted in tries, never in time, so that a slow computer
 * gets the same picture, only later (D3).
 */
import { FLAT, SPAN, type Sheet, type Tangle } from "./sheet";

/** Numbers from 0 up to 1, the same ones for the same seed everywhere (mulberry32). */
export function random(seed: number): () => number {
  let a = seed;
  return () => {
    a = (a + 0x6d2b79f5) | 0;
    let t = Math.imul(a ^ (a >>> 15), 1 | a);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

/** Cosine and sine of the angles a part of a chain is turned by, up to half a turn. */
const TURNS = [[0.98, 0.199], [0.923, 0.385], [0.8, 0.6], [0.6, 0.8], [0, 1], [-0.6, 0.8], [-1, 0]];
/** The share of tries that go to a card with something wrong with it. */
const AIM = 0.5;
/** Tries between two looks at what is wrong. */
const LOOK_AGAIN = 60;

/** What a card that was there before the update costs once it moves, and more the further it goes. */
const LEAVING = { any: 0.7, span: 0.5 };

/** The cards that were there before an update, and how many of them may leave their places at once (R4). */
export interface Held {
  /** 1 for each card that was there. */
  was: Uint8Array;
  x: Float64Array;
  y: Float64Array;
  most: number;
}

/**
 * Tries `tries` moves of `cards`: one card, two swapped, or everything on one
 * side of a card moved, turned or mirrored. A worse picture is let through at
 * first, by up to `heat`, and less and less; the best one is kept. All other
 * cards stay where they are.
 */
export function untangle(
  s: Sheet, cards: readonly number[], tries: number, heat: number, seed: number, held?: Held,
): void {
  if (cards.length === 0) return;
  const { x, y, size } = s;
  const r = random(seed);
  const int = (n: number) => (r() * n) | 0;
  const pick = <T>(list: readonly T[]): T => list[int(list.length)];
  const free = new Uint8Array(size);
  for (const i of cards) free[i] = 1;

  // The move being tried: card `moved[u]` goes to (goalX[u], goalY[u]).
  let moved: readonly number[] = [];
  const goalX = new Float64Array(size), goalY = new Float64Array(size);
  const shift = (list: readonly number[], byX: number, byY: number): boolean => {
    moved = list;
    for (let u = 0; u < list.length; u++) {
      goalX[u] = x[list[u]] + byX;
      goalY[u] = y[list[u]] + byY;
    }
    return true;
  };
  /** Multiplies by the matrix (a b, c d) around (cx, cy), then shifts. */
  const turn = (
    list: readonly number[], a: number, b: number, c: number, d: number,
    cx: number, cy: number, byX = 0, byY = 0,
  ): boolean => {
    moved = list;
    for (let u = 0; u < list.length; u++) {
      const dx = x[list[u]] - cx, dy = y[list[u]] - cy;
      goalX[u] = a * dx + b * dy + cx + byX;
      goalY[u] = c * dx + d * dy + cy + byY;
    }
    return true;
  };
  /** Mirrors on the line through cards `p` and `q`. */
  const mirror = (list: readonly number[], p: number, q: number, byX = 0, byY = 0): boolean => {
    const ux = x[q] - x[p], uy = y[q] - y[p];
    const f = 2 / (ux * ux + uy * uy || 1);
    return turn(list, f * ux * ux - 1, f * ux * uy, f * ux * uy, f * uy * uy - 1, x[p], y[p], byX, byY);
  };

  /** Card `i` and all that hangs on it when `from` and `other` are taken away. */
  const sides = new Map<number, number[]>();
  const side = (i: number, from: number, other = from): readonly number[] => {
    const key = (i * size + from) * size + other;
    let found = sides.get(key);
    if (!found) {
      const seen = new Set([i]);
      for (const j of seen) {
        for (const next of s.near[j]) if (next !== from && next !== other && s.on[next] === 1) seen.add(next);
      }
      sides.set(key, (found = [...seen]));
    }
    return found;
  };

  const away = (i: number) => held!.was[i] === 1 && (x[i] !== held!.x[i] || y[i] !== held!.y[i]);
  /** Counts in `gone` which of the cards being moved have left their places, and says what that costs. */
  let gone = 0;
  const leaving = (): number => {
    gone = 0;
    if (!held) return 0;
    let sum = 0;
    for (let u = 0; u < moved.length; u++) {
      const i = moved[u];
      if (!away(i)) continue;
      gone++;
      const dx = x[i] - held.x[i], dy = y[i] - held.y[i];
      sum += LEAVING.any + (LEAVING.span * Math.sqrt(dx * dx + dy * dy)) / SPAN;
    }
    return sum;
  };

  let tangles: Tangle[] = [];
  /** Works out a move; `false` if it came to nothing. */
  const propose = (left: number): boolean => {
    let i = pick(cards);
    let over = -1;
    if (tangles.length > 0 && r() < AIM) {
      const t = pick(tangles);
      if (t.crossing) {
        const [line, other] = r() < 0.5 ? [t.line, t.with] : [t.with, t.line];
        i = r() < 0.5 ? s.from[line] : s.to[line];
        over = other;
      } else if (r() < 0.5) {
        i = t.with;
        over = t.line;
      } else i = r() < 0.5 ? s.from[t.line] : s.to[t.line];
    }
    if (free[i] === 0) return false;
    const nearby = s.near[i];
    const from = pick(nearby);
    if (s.on[from] === 0) return false;
    // Back to where it was, alone or with what hangs on it.
    if (held && held.was[i] === 1 && r() < 0.1) {
      moved = r() < 0.6 ? [i] : side(i, from);
      for (let u = 0; u < moved.length; u++) {
        const j = moved[u];
        goalX[u] = held.was[j] === 1 ? held.x[j] : x[j];
        goalY[u] = held.was[j] === 1 ? held.y[j] : y[j];
      }
      return true;
    }
    const reach = 30 + 330 * left;
    const byX = (r() - 0.5) * 2 * reach, byY = (r() - 0.5) * 1.6 * reach;
    const kind = r();
    // To the other side of the line it is tangled up with.
    if (over !== -1 && kind < 0.35) {
      return mirror(kind < 0.2 ? [i] : side(i, from), s.from[over], s.to[over], byX / 2, byY / 2);
    }
    // To where its distances to all others want it.
    if (r() < 0.3) {
      let wx = 0, wy = 0, sum = 0;
      for (let j = 0; j < size; j++) {
        if (j === i || s.on[j] === 0) continue;
        const weight = s.weight[i * size + j];
        const dx = x[i] - x[j], dy = y[i] - y[j];
        const f = s.want[i * size + j] / (Math.sqrt(dx * dx + dy * dy * FLAT * FLAT) || 1);
        wx += weight * (x[j] + dx * f - x[i]);
        wy += weight * (y[j] + dy * f - y[i]);
        sum += weight;
      }
      const far = 0.2 + r() * 0.9;
      return shift(r() < 0.5 ? side(i, from) : [i], (wx / sum) * far + byX * 0.1, (wy / sum) * far + byY * 0.1);
    }
    if (kind < 0.45) return shift([i], byX, byY);
    // Somewhere else around its neighbour.
    if (kind < 0.57) {
      return shift([i], x[from] + (r() - 0.5) * 2.4 * SPAN - x[i], y[from] + (r() - 0.5) * 2 * SPAN - y[i]);
    }
    if (kind < 0.64) {
      const o = pick(cards);
      moved = [i, o];
      [goalX[0], goalY[0], goalX[1], goalY[1]] = [x[o], y[o], x[i], y[i]];
      return o !== i;
    }
    // Between two cards that hold it: what hangs on `i` flips to the other side.
    if (kind < 0.74) {
      const next = pick(s.near[from]);
      const other = r() < 0.5 ? next : pick(s.near[next]);
      if (other === i || other === from || s.on[other] === 0) return false;
      return mirror(side(i, from, other), from, other);
    }
    // All that hangs on `i`, around the card it hangs on.
    const part = side(i, from);
    if (kind < 0.79) return shift(part, byX, byY);
    if (kind >= 0.94) return mirror(part, from, i);
    const [c, sine] = pick(TURNS);
    const w = r() < 0.5 ? sine : -sine;
    return turn(part, c, -w, w, c, x[from], y[from]);
  };

  const oldX = new Float64Array(size), oldY = new Float64Array(size);
  const put = (atX: Float64Array, atY: Float64Array) => {
    for (let u = 0; u < moved.length; u++) {
      x[moved[u]] = atX[u];
      y[moved[u]] = atY[u];
    }
  };
  /** How many cards have left their places in all. */
  let allGone = held ? cards.filter(away).length : 0;
  // What the picture costs compared to the one at the start.
  let now = 0;
  let best = 0;
  let kept = s.copy();
  let isBest = false;
  for (let t = 0; t < tries; t++) {
    const toGo = 1 - t / tries;
    if (t % LOOK_AGAIN === 0) tangles = s.tangles();
    // Moving most of a chain is the same as moving the rest the other way.
    if (!propose(toGo) || (moved.length > 1 && moved.length > cards.length / 2)) continue;
    if (moved.some((i) => free[i] === 0)) continue;
    // Often a card goes back to where it still is. That would change nothing.
    if (moved.every((i, u) => goalX[u] === x[i] && goalY[u] === y[i])) continue;
    for (let u = 0; u < moved.length; u++) {
      oldX[u] = x[moved[u]];
      oldY[u] = y[moved[u]];
    }
    const bar = heat * toGo * toGo;
    // `price`: what more cards out of their places cost, or cards further out.
    let [price, more] = [0, 0];
    if (held) {
      price -= leaving();
      more -= gone;
      put(goalX, goalY);
      price += leaving();
      more += gone;
      put(oldX, oldY);
      if (more > 0 && allGone + more > held.most) continue;
    }
    const before = s.costAgain(moved);
    put(goalX, goalY);
    const change = s.cost(moved, before + bar - price) - before + price;
    if (change > bar) {
      put(oldX, oldY);
      continue;
    }
    // The best picture is copied only when it is about to be left.
    if (isBest && change > 0) {
      put(oldX, oldY);
      kept = s.copy();
      isBest = false;
      put(goalX, goalY);
    }
    allGone += more;
    now += change;
    if (now < best - 1e-9) {
      best = now;
      isBest = true;
    }
  }
  if (!isBest) s.restore(kept);
}

/**
 * Moves `cards` anywhere at all as long as that leaves no more crossings, until
 * there are none. Says how many tries it took.
 */
export function unknot(s: Sheet, cards: readonly number[], tries: number, seed: number): number {
  const { x, y } = s;
  const r = random(seed);
  const int = (n: number) => (r() * n) | 0;
  const field = SPAN * 2 * Math.sqrt(cards.length);
  const crossings = () => s.tangles().filter((t) => t.crossing);
  /** Whether card `i` is in more than `most` crossings where it is now. */
  const isInMore = (i: number, most: number) => {
    let sum = 0;
    for (const l of s.linesOf[i]) {
      if (!s.drawn(l)) continue;
      for (let k = 0; k < s.from.length; k++) {
        if (s.drawn(k) && !s.meet(l, k) && s.crosses(l, k) && ++sum > most) return true;
      }
    }
    return false;
  };
  const free = new Uint8Array(s.size);
  for (const i of cards) free[i] = 1;
  let left = crossings();
  let t = 0;
  for (; t < tries && left.length > 0; t++) {
    let i = cards[int(cards.length)];
    if (r() < 0.6) {
      const c = left[int(left.length)];
      const line = r() < 0.5 ? c.line : c.with;
      i = r() < 0.5 ? s.from[line] : s.to[line];
    }
    if (free[i] === 0) continue;
    const before = s.crossingsAt(i);
    if (before === 0 && r() < 0.5) continue;
    const [oldX, oldY] = [x[i], y[i]];
    const next = s.near[i][int(s.near[i].length)];
    if (r() < 0.4 || s.on[next] === 0) {
      x[i] = (r() - 0.5) * field;
      y[i] = (r() - 0.5) * field;
    } else {
      x[i] = x[next] + (r() - 0.5) * 2 * SPAN;
      y[i] = y[next] + (r() - 0.5) * 2 * SPAN;
    }
    if (isInMore(i, before)) [x[i], y[i]] = [oldX, oldY];
    else if (before > 0) left = crossings();
  }
  return t;
}

/** Pulls `cards` to the distances their lines ask for, whatever crosses. */
export function relax(s: Sheet, cards: readonly number[], rounds: number): void {
  const { x, y, hops, size } = s;
  for (let t = 0; t < rounds; t++) {
    let most = 0;
    for (const i of cards) {
      let [sumX, sumY, sum] = [0, 0, 0];
      for (const j of cards) {
        if (j === i) continue;
        const d = hops[i * size + j];
        const weight = 1 / (d * d);
        const dx = x[i] - x[j], dy = (y[i] - y[j]) * FLAT;
        const f = (d * SPAN) / (Math.sqrt(dx * dx + dy * dy) || 1);
        sumX += weight * (x[j] + dx * f);
        sumY += weight * (y[j] + (dy * f) / FLAT);
        sum += weight;
      }
      const dx = sumX / sum - x[i], dy = sumY / sum - y[i];
      most = Math.max(most, dx * dx + dy * dy);
      x[i] += dx;
      y[i] += dy;
    }
    if (most < 1) return;
  }
}
