/**
 * Cards while a place is looked for, one chain's or the whole map's, and what
 * is wrong with where they are. Lines are straight here, between the cards' middles (#688, "The
 * rules"). The search asks for costs hundreds of thousands of times per
 * picture, so this works on arrays of numbers and allocates nothing.
 */
import { CARD } from "../picture";
import type { Chain } from "./cards";
import { Faults, HALF } from "./faults";

/** How far apart two cards with a line between them want to be, side by side. */
export const SPAN = 330;
/** Cards are wide and low, so they may be this much closer one above the other. */
export const FLAT = 1.5;
/** Cards closer than this count as overlapping. */
const APART = 12;
/** Cards want at least this much between them. */
const ROOM = { x: 34, y: 30 };
/** Between cards of different chains, single systems included (#688 D8). */
export const CHAIN_GAP = 90;
/**
 * A crossing, a line behind a card or two cards overlapping. So much more
 * than anything else that short lines never pay for one (#688 D1).
 */
const FAULT = 100;
const COST = { crowded: 12, narrow: 0.8 };

const NEAR = { x: CARD.width + ROOM.x, y: CARD.height + ROOM.y };

/** Something wrong: `line` crosses line `with`, or passes behind card `with`. */
export interface Tangle {
  line: number;
  with: number;
  crossing: boolean;
}

/** What a sheet is made for: cards and the lines between them. */
export type Cards = Pick<Chain, "cards" | "lines">;

export class Sheet {
  /**
   * What two cards that overlap cost, or two of different chains that are too
   * close. In an update more than undoing any fault is worth (R7, D8).
   */
  clash = FAULT;
  readonly size: number;
  /** Each card's place in `Cards.cards`, by its ID. */
  readonly index: ReadonlyMap<string, number>;
  /** Middles of the cards, by that place. */
  readonly x: Float64Array;
  readonly y: Float64Array;
  /** 1 for the cards on the sheet; the others and their lines don't count yet. */
  readonly on: Uint8Array;
  /** Each card's neighbours, and its lines. */
  readonly near: number[][];
  readonly linesOf: number[][];
  /** The two ends of each line, and how many connections it stands for. */
  readonly from: Int32Array;
  readonly to: Int32Array;
  readonly count: Int32Array;
  /** Lines between each two cards on the shortest way, `size` per card. 0 for cards of different chains. */
  readonly hops: Uint16Array;
  /** How far apart each two cards want to be, and how much that counts. */
  readonly want: Float64Array;
  readonly weight: Float64Array;
  /** What is wrong, as it was found the last time. */
  readonly #faults: Faults;
  /** Scratch space of `cost`. */
  readonly #mine: Uint8Array;
  readonly #moving: Uint8Array;
  readonly #own: Int32Array;

  constructor(chain: Cards) {
    const n = (this.size = chain.cards.length);
    const index = (this.index = new Map(chain.cards.map((id, i) => [id, i])));
    this.x = new Float64Array(n);
    this.y = new Float64Array(n);
    this.on = new Uint8Array(n);
    this.near = chain.cards.map(() => []);
    this.linesOf = chain.cards.map(() => []);
    this.from = Int32Array.from(chain.lines, (l) => index.get(l.a)!);
    this.to = Int32Array.from(chain.lines, (l) => index.get(l.b)!);
    this.count = Int32Array.from(chain.lines, (l) => l.ids.length);
    for (let l = 0; l < chain.lines.length; l++) {
      const [a, b] = [this.from[l], this.to[l]];
      this.near[a].push(b);
      this.near[b].push(a);
      this.linesOf[a].push(l);
      this.linesOf[b].push(l);
    }
    this.hops = new Uint16Array(n * n);
    for (let i = 0; i < n; i++) {
      const queue = [i];
      for (const j of queue) {
        for (const next of this.near[j]) {
          if (next === i || this.hops[i * n + next] !== 0) continue;
          this.hops[i * n + next] = this.hops[i * n + j] + 1;
          queue.push(next);
        }
      }
    }
    this.want = Float64Array.from(this.hops, (d) => d * SPAN);
    this.weight = Float64Array.from(this.hops, (d) =>
      d === 0 ? 0 : 1 / (SPAN * SPAN * d * d * (d > 2 ? 2 : 1)));
    this.#faults = new Faults(this);
    this.#mine = new Uint8Array(chain.lines.length);
    this.#moving = new Uint8Array(n);
    this.#own = new Int32Array(chain.lines.length);
  }

  /** What is wrong around `cards`. Stops adding up once that is over `most`. */
  cost(cards: readonly number[], most = Infinity): number {
    return this.#cost(cards, most, null);
  }

  /**
   * The same for cards that are all on the sheet, and faster if few have moved
   * since this, `tangles` or `faults` was last asked for.
   */
  costAgain(cards: readonly number[]): number {
    this.#faults.update();
    return this.#cost(cards, Infinity, this.#faults);
  }

  /**
   * Adds up `cost`, always in the same order, as rounding depends on it. What
   * `known` says is fine would add nothing and is skipped.
   */
  #cost(cards: readonly number[], most: number, known: Faults | null): number {
    const { x, y, on, size, want, weight, from, to, count, linesOf } = this;
    const [mine, moving, own] = [this.#mine, this.#moving, this.#own];
    const { w, h } = HALF;
    const lines = from.length;
    let owned = 0;
    let sum = 0;
    for (let u = 0; u < cards.length; u++) {
      const i = cards[u];
      moving[i] = 1;
      const at = linesOf[i];
      for (let v = 0; v < at.length; v++) {
        if (mine[at[v]] === 1) continue;
        mine[at[v]] = 1;
        own[owned++] = at[v];
      }
    }
    // Faults first: they cost most, so a bad try is dropped soonest.
    for (let u = 0; u < owned && sum <= most; u++) {
      const l = own[u];
      const a = from[l], b = to[l];
      if (on[a] === 0 || on[b] === 0) continue;
      const ax = x[a], ay = y[a], bx = x[b], by = y[b];
      const px = bx - ax, py = by - ay;
      const left = ax < bx ? ax : bx, right = ax < bx ? bx : ax;
      const top = ay < by ? ay : by, bottom = ay < by ? by : ay;
      const others = known?.isLineFine(l) ? 0 : lines;
      for (let k = 0; k < others; k++) {
        // Two of these cards' own lines are compared once.
        if (mine[k] === 1 && k <= l) continue;
        const c = from[k], d = to[k];
        if (on[c] === 0 || on[d] === 0) continue;
        const cx = x[c], cy = y[c], dx = x[d], dy = y[d];
        if (c === a || c === b || d === a || d === b) {
          // Two lines leaving a card in nearly the same direction look like one.
          const shared = c === a || c === b ? c : d;
          const m = a === shared ? b : a;
          const o = c === shared ? d : c;
          const ux = x[m] - x[shared], uy = y[m] - y[shared];
          const vx = x[o] - x[shared], vy = y[o] - y[shared];
          const much = tooNarrow(ux, uy, vx, vy);
          if (much !== 0) sum += COST.narrow * much;
          continue;
        }
        if ((cx < left && dx < left) || (cx > right && dx > right)) continue;
        if ((cy < top && dy < top) || (cy > bottom && dy > bottom)) continue;
        if (px * (cy - ay) - py * (cx - ax) > 0 === px * (dy - ay) - py * (dx - ax) > 0) continue;
        const qx = dx - cx, qy = dy - cy;
        if (qx * (ay - cy) - qy * (ax - cx) > 0 !== qx * (by - cy) - qy * (bx - cx) > 0) {
          sum += FAULT * count[l] * count[k];
        }
      }
      // Cards these lines pass behind.
      if (known?.hasNoCards(l)) continue;
      const reach = (px < 0 ? -px : px) * h + (py < 0 ? -py : py) * w;
      for (let i = 0; i < size; i++) {
        const ix = x[i], iy = y[i];
        if (ix < left - w || ix > right + w || iy < top - h || iy > bottom + h) continue;
        if (i === a || i === b || on[i] === 0) continue;
        const off = px * (ay - iy) - py * (ax - ix);
        if (off < reach && off > -reach) sum += FAULT;
      }
    }
    // Other lines behind these cards.
    for (let u = 0; u < cards.length && sum <= most; u++) {
      if (known?.hasNoLines(cards[u])) continue;
      const ix = x[cards[u]], iy = y[cards[u]];
      for (let k = 0; k < lines; k++) {
        if (mine[k] === 1) continue;
        const c = from[k], d = to[k];
        const cx = x[c] - ix, dx = x[d] - ix;
        if ((cx < -w && dx < -w) || (cx > w && dx > w)) continue;
        const cy = y[c] - iy, dy = y[d] - iy;
        if ((cy < -h && dy < -h) || (cy > h && dy > h)) continue;
        if (on[c] === 0 || on[d] === 0) continue;
        const px = dx - cx, py = dy - cy;
        const off = px * cy - py * cx;
        const reach = (px < 0 ? -px : px) * h + (py < 0 ? -py : py) * w;
        if (off < reach && off > -reach) sum += FAULT;
      }
    }
    // Cards too close to each other, and distances: each two cards want to be
    // as far apart as there are lines between them.
    for (let u = 0; u < cards.length && sum <= most; u++) {
      const i = cards[u];
      const ix = x[i], iy = y[i], row = i * size;
      for (let j = 0; j < size; j++) {
        if (j === i || on[j] === 0 || (moving[j] === 1 && j < i)) continue;
        const dx = ix - x[j], dy = iy - y[j];
        if (want[row + j] === 0) {
          if (tooClose(dx, dy, CHAIN_GAP)) sum += this.clash;
          continue;
        }
        if (dx < NEAR.x && dx > -NEAR.x && dy < NEAR.y && dy > -NEAR.y) {
          const inX = NEAR.x - (dx < 0 ? -dx : dx);
          const inY = NEAR.y - (dy < 0 ? -dy : dy);
          const p = inX / 100, q = inY / 60;
          sum += COST.crowded * (0.2 + (p < q ? p : q));
          if (inX > ROOM.x - APART && inY > ROOM.y - APART) sum += this.clash;
        }
        const off = Math.sqrt(dx * dx + dy * dy * (FLAT * FLAT)) - want[row + j];
        sum += off * off * weight[row + j];
      }
    }
    for (let u = 0; u < cards.length; u++) moving[cards[u]] = 0;
    for (let u = 0; u < owned; u++) mine[own[u]] = 0;
    return sum;
  }

  /** Whether lines `l` and `k`, which share no card, cross. */
  crosses(l: number, k: number): boolean {
    const { x, y, from, to } = this;
    const a = from[l], b = to[l], c = from[k], d = to[k];
    const px = x[b] - x[a], py = y[b] - y[a];
    if (px * (y[c] - y[a]) - py * (x[c] - x[a]) > 0 === px * (y[d] - y[a]) - py * (x[d] - x[a]) > 0) return false;
    const qx = x[d] - x[c], qy = y[d] - y[c];
    return qx * (y[a] - y[c]) - qy * (x[a] - x[c]) > 0 !== qx * (y[b] - y[c]) - qy * (x[b] - x[c]) > 0;
  }

  /** Whether line `l` passes behind card `i`, which isn't one of its ends. */
  hides(l: number, i: number): boolean {
    return this.passes(l, i, HALF);
  }

  /** Whether line `l` passes through the box around card `i` of `half` that width and height. */
  passes(l: number, i: number, half: { w: number; h: number }): boolean {
    const { x, y, from, to } = this;
    return behind(x[from[l]] - x[i], y[from[l]] - y[i], x[to[l]] - x[i], y[to[l]] - y[i], half.w, half.h);
  }

  /** Whether lines `l` and `k`, which share a card, leave it in nearly the same direction. */
  isNarrow(l: number, k: number): boolean {
    const { x, y, from, to } = this;
    const shared = from[l] === from[k] || from[l] === to[k] ? from[l] : to[l];
    const [m, o] = [from[l] + to[l] - shared, from[k] + to[k] - shared];
    return tooNarrow(x[m] - x[shared], y[m] - y[shared], x[o] - x[shared], y[o] - y[shared]) !== 0;
  }

  /** Whether lines `l` and `k` share a card. */
  meet(l: number, k: number): boolean {
    const { from, to } = this;
    return from[l] === from[k] || from[l] === to[k] || to[l] === from[k] || to[l] === to[k];
  }

  /** Whether both ends of line `l` are on the sheet. */
  drawn(l: number): boolean {
    return this.on[this.from[l]] === 1 && this.on[this.to[l]] === 1;
  }

  /** Every crossing and every line behind a card. */
  tangles(): Tangle[] {
    return this.#faults.tangles();
  }

  /** How many crossings the lines of card `i` are in. */
  crossingsAt(i: number): number {
    return this.#faults.crossingsAt(i);
  }

  /** Whether card `i` overlaps another, or is too close to one of another chain. */
  overlaps(i: number): boolean {
    const { x, y, on, hops } = this;
    for (let j = 0; j < this.size; j++) {
      if (j === i || on[j] === 0) continue;
      const dx = x[i] - x[j], dy = y[i] - y[j];
      if (hops[i * this.size + j] === 0) {
        if (tooClose(dx, dy, CHAIN_GAP)) return true;
      } else if (overlap(dx, dy)) return true;
    }
    return false;
  }

  /**
   * The faults as the rules count them (#688, "The rules"): crossings and
   * lines behind cards, for each connection a line stands for. `tangles` and
   * `cost` are stricter, as they want room between a line and a card.
   */
  faults(): number {
    return this.#faults.all();
  }

  /** The faults line `l` is in. */
  faultsOf(l: number): number {
    return this.#faults.of(l);
  }

  /** Where every card is, to go back to with `restore`. */
  copy(): { x: Float64Array; y: Float64Array } {
    return { x: this.x.slice(), y: this.y.slice() };
  }

  restore(places: { x: Float64Array; y: Float64Array }): void {
    this.x.set(places.x);
    this.y.set(places.y);
  }
}

/** Whether two cards of a chain whose middles are this far apart count as overlapping. */
export function overlap(dx: number, dy: number): boolean {
  return (dx < 0 ? -dx : dx) < CARD.width + APART && (dy < 0 ? -dy : dy) < CARD.height + APART;
}

/** Whether two cards of a chain whose middles are this far apart are closer than cards want to be. */
export function isCrowded(dx: number, dy: number): boolean {
  return (dx < 0 ? -dx : dx) < NEAR.x && (dy < 0 ? -dy : dy) < NEAR.y;
}

/** Whether two cards whose middles are this far apart have less than `gap` between them. */
export function tooClose(dx: number, dy: number, gap: number): boolean {
  const byX = (dx < 0 ? -dx : dx) - CARD.width, byY = (dy < 0 ? -dy : dy) - CARD.height;
  if (byX >= gap || byY >= gap) return false;
  const x = byX > 0 ? byX : 0, y = byY > 0 ? byY : 0;
  return x * x + y * y < gap * gap;
}

/** How much too narrow the angle between two directions is: 0 if it isn't, 1 if there is none. */
function tooNarrow(ux: number, uy: number, vx: number, vy: number): number {
  const dot = ux * vx + uy * vy;
  const both = (ux * ux + uy * uy) * (vx * vx + vy * vy);
  return dot > 0 && dot * dot > 0.81 * both ? 10 * dot / Math.sqrt(both) - 9 : 0;
}

/** Whether the line from (ax, ay) to (bx, by) passes through the box around (0, 0) of half that width and height. */
function behind(ax: number, ay: number, bx: number, by: number, w: number, h: number): boolean {
  if ((ax <= -w && bx <= -w) || (ax >= w && bx >= w)) return false;
  if ((ay <= -h && by <= -h) || (ay >= h && by >= h)) return false;
  const px = bx - ax, py = by - ay;
  const off = px * ay - py * ax;
  const reach = (px < 0 ? -px : px) * h + (py < 0 ? -py : py) * w;
  return off < reach && off > -reach;
}
