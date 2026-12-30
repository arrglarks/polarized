/**
 * What is wrong on a sheet, kept from one time it is asked for to the next.
 * The search asks over and over with only a few cards moved in between, so
 * only those and their lines are looked at again.
 */
import { CARD } from "../picture";
import type { Sheet, Tangle } from "./sheet";

/** Two lines: nothing wrong, leaving a card in nearly the same direction, or crossing. */
const FINE = 0, NARROW = 1, CROSSING = 2;
/** A line and a card: well apart, just clear of it, too near, or behind it as the rules count that (#688, "The rules"). */
const APART = 0, CLEAR = 1, TOO_NEAR = 2, BEHIND = 3;

/** Half of a card's box with `room` around it. */
const halfBox = (room: number) => ({ w: CARD.width / 2 + room, h: CARD.height / 2 + room });
/** A line through this box around a card counts as behind it for the search. */
export const HALF = halfBox(10);
/** And for the rules. */
const RULED = halfBox(-1);
/** `Sheet.cost` finds nothing wrong with a line that stays out of this one. */
const NEAR = halfBox(11);

/**
 * Finds out by itself what has moved. Works for a sheet on which the cards and
 * lines stay the same ones.
 */
export class Faults {
  readonly #s: Sheet;
  /** The sheet as it was the last time. */
  readonly #x: Float64Array;
  readonly #y: Float64Array;
  readonly #on: Uint8Array;
  /** How each two lines get on, as many per line as there are lines. */
  readonly #pairs: Uint8Array;
  /** How each line passes each card, as many per line as there are cards. */
  readonly #passes: Uint8Array;
  /** Per line, how many others it crosses, how many aren't fine with it, and how many cards it isn't well apart from. */
  readonly #crossings: Int32Array;
  readonly #lines: Int32Array;
  readonly #cards: Int32Array;
  /** Per card, how many lines aren't well apart from it. */
  readonly #under: Int32Array;
  /** Scratch space: which side of a line each card is on. */
  readonly #side: Uint8Array;

  constructor(s: Sheet) {
    const [lines, cards] = [s.from.length, s.size];
    this.#s = s;
    this.#x = new Float64Array(cards);
    this.#y = new Float64Array(cards);
    this.#on = new Uint8Array(cards);
    this.#pairs = new Uint8Array(lines * lines);
    this.#passes = new Uint8Array(lines * cards);
    this.#crossings = new Int32Array(lines);
    this.#lines = new Int32Array(lines);
    this.#cards = new Int32Array(lines);
    this.#under = new Int32Array(cards);
    this.#side = new Uint8Array(cards);
  }

  /** Every crossing and every line too near a card, by line. */
  tangles(): Tangle[] {
    this.update();
    const { size, from: { length: lines } } = this.#s;
    const out: Tangle[] = [];
    for (let l = 0; l < lines; l++) {
      if (this.#crossings[l] > 0) {
        for (let k = 0; k < l; k++) if (this.#pairs[l * lines + k] === CROSSING) out.push({ line: l, with: k, crossing: true });
      }
      if (this.#cards[l] > 0) {
        for (let i = 0; i < size; i++) if (this.#passes[l * size + i] >= TOO_NEAR) out.push({ line: l, with: i, crossing: false });
      }
    }
    return out;
  }

  /** The faults as the rules count them: for each connection a line stands for. */
  all(): number {
    this.update();
    let sum = 0;
    for (let l = 0; l < this.#lines.length; l++) sum += this.#of(l, l);
    return sum;
  }

  /** The faults line `l` is in. */
  of(l: number): number {
    this.update();
    return this.#of(l, this.#lines.length);
  }

  /** How many crossings the lines of card `i` are in. */
  crossingsAt(i: number): number {
    this.update();
    return this.#s.linesOf[i].reduce((sum, l) => sum + this.#crossings[l], 0);
  }

  // What costs nothing, so that `Sheet.costAgain` needn't look. These go by the last `update`.

  /** Whether line `l` is fine with all others. */
  isLineFine(l: number): boolean {
    return this.#lines[l] === 0;
  }

  /** Whether line `l` is well apart from all cards but its own. */
  hasNoCards(l: number): boolean {
    return this.#cards[l] === 0;
  }

  /** Whether all lines but its own are well apart from card `i`. */
  hasNoLines(i: number): boolean {
    return this.#under[i] === 0;
  }

  /** The faults line `l` is in, but for crossings with line `most` and those after it. */
  #of(l: number, most: number): number {
    const { size, count, from: { length: lines } } = this.#s;
    let sum = 0;
    if (this.#crossings[l] > 0) {
      for (let k = 0; k < most; k++) if (this.#pairs[l * lines + k] === CROSSING) sum += count[l] * count[k];
    }
    if (this.#cards[l] > 0) {
      for (let i = 0; i < size; i++) if (this.#passes[l * size + i] === BEHIND) sum += count[l];
    }
    return sum;
  }

  /** Looks again at the cards that have moved, come or gone since the last time. */
  update(): void {
    const s = this.#s;
    const { x, y, on, size, linesOf, from: { length: lines } } = s;
    const cards: number[] = [];
    const again = new Set<number>();
    for (let i = 0; i < size; i++) {
      if (x[i] === this.#x[i] && y[i] === this.#y[i] && on[i] === this.#on[i]) continue;
      this.#x[i] = x[i];
      this.#y[i] = y[i];
      this.#on[i] = on[i];
      cards.push(i);
      for (const l of linesOf[i]) again.add(l);
    }
    for (const l of again) {
      this.#lookAtLines(l);
      for (let i = 0; i < size; i++) this.#lookAtCard(l, i);
    }
    for (const i of cards) for (let l = 0; l < lines; l++) if (!again.has(l)) this.#lookAtCard(l, i);
  }

  /**
   * Looks at line `l` and all others. What crosses is what `Sheet.crosses`
   * says and nothing quicker: because of rounding it finds a few crossings
   * between lines that are far apart but in line, and pictures depend on it.
   */
  #lookAtLines(l: number): void {
    const s = this.#s;
    const { x, y, from, to, size } = s;
    const [a, b, drawn, side] = [from[l], to[l], s.drawn(l), this.#side];
    const [ax, ay] = [x[a], y[a]];
    const px = x[b] - ax, py = y[b] - ay;
    for (let i = 0; i < size; i++) side[i] = px * (y[i] - ay) - py * (x[i] - ax) > 0 ? 1 : 0;
    for (let k = 0; k < from.length; k++) {
      const c = from[k], d = to[k];
      const meet = c === a || c === b || d === a || d === b;
      let now = FINE;
      // Most lines have both ends on the same side of this one, and so can't cross it.
      if (drawn && k !== l && (meet || side[c] !== side[d]) && s.drawn(k)) {
        if (meet) now = s.isNarrow(l, k) ? NARROW : FINE;
        else now = s.crosses(l, k) ? CROSSING : FINE;
      }
      this.#setPair(l, k, now);
    }
  }

  /** Notes how lines `l` and `k` get on now. */
  #setPair(l: number, k: number, now: number): void {
    const lines = this.#lines.length;
    const was = this.#pairs[l * lines + k];
    if (now === was) return;
    this.#pairs[l * lines + k] = this.#pairs[k * lines + l] = now;
    const crossings = Number(now === CROSSING) - Number(was === CROSSING);
    this.#crossings[l] += crossings;
    this.#crossings[k] += crossings;
    const wrong = Number(now !== FINE) - Number(was !== FINE);
    this.#lines[l] += wrong;
    this.#lines[k] += wrong;
  }

  /** Looks at line `l` and card `i`. */
  #lookAtCard(l: number, i: number): void {
    const s = this.#s;
    let now = APART;
    if (s.passes(l, i, NEAR) && s.on[i] === 1 && i !== s.from[l] && i !== s.to[l] && s.drawn(l)) {
      now = !s.passes(l, i, HALF) ? CLEAR : s.passes(l, i, RULED) ? BEHIND : TOO_NEAR;
    }
    const at = l * s.size + i;
    const was = this.#passes[at];
    if (now === was) return;
    this.#passes[at] = now;
    const near = Number(now !== APART) - Number(was !== APART);
    this.#cards[l] += near;
    this.#under[i] += near;
  }
}
