/**
 * What is wrong on a sheet, kept from one count to the next. The search counts
 * over and over with only a few cards moved in between, so only those and
 * their lines are looked at again.
 */
import type { Sheet, Tangle } from "./sheet";

/** How a line passes a card: clear of it, too near, or behind it as the rules count that (#688, "The rules"). */
const CLEAR = 0, TOO_NEAR = 1, BEHIND = 2;

export class Faults {
  readonly #s: Sheet;
  /** The sheet as it was at the last count. */
  readonly #x: Float64Array;
  readonly #y: Float64Array;
  readonly #on: Uint8Array;
  /** 1 for each two lines that cross, as many per line as there are lines. */
  readonly #crossed: Uint8Array;
  /** How each line passes each card, as many per line as there are cards. */
  readonly #passes: Uint8Array;
  /** Per line, how many others it crosses, and how many cards it is too near to. */
  readonly #crossings: Int32Array;
  readonly #cards: Int32Array;

  constructor(s: Sheet) {
    const [lines, cards] = [s.from.length, s.size];
    this.#s = s;
    this.#x = new Float64Array(cards);
    this.#y = new Float64Array(cards);
    this.#on = new Uint8Array(cards);
    this.#crossed = new Uint8Array(lines * lines);
    this.#passes = new Uint8Array(lines * cards);
    this.#crossings = new Int32Array(lines);
    this.#cards = new Int32Array(lines);
  }

  /** Every crossing and every line too near a card, by line. */
  tangles(): Tangle[] {
    this.#update();
    const { size, from: { length: lines } } = this.#s;
    const out: Tangle[] = [];
    for (let l = 0; l < lines; l++) {
      if (this.#crossings[l] > 0) {
        for (let k = 0; k < l; k++) if (this.#crossed[l * lines + k] === 1) out.push({ line: l, with: k, crossing: true });
      }
      if (this.#cards[l] > 0) {
        for (let i = 0; i < size; i++) if (this.#passes[l * size + i] !== CLEAR) out.push({ line: l, with: i, crossing: false });
      }
    }
    return out;
  }

  /** The faults as the rules count them: for each connection a line stands for. */
  all(): number {
    this.#update();
    let sum = 0;
    for (let l = 0; l < this.#crossings.length; l++) sum += this.#of(l, l);
    return sum;
  }

  /** The faults line `l` is in. */
  of(l: number): number {
    this.#update();
    return this.#of(l, this.#crossings.length);
  }

  /** How many crossings the lines of card `i` are in. */
  crossingsAt(i: number): number {
    this.#update();
    return this.#s.linesOf[i].reduce((sum, l) => sum + this.#crossings[l], 0);
  }

  /** The faults line `l` is in, but for crossings with line `most` and those after it. */
  #of(l: number, most: number): number {
    const { size, count, from: { length: lines } } = this.#s;
    let sum = 0;
    if (this.#crossings[l] > 0) {
      for (let k = 0; k < most; k++) if (this.#crossed[l * lines + k] === 1) sum += count[l] * count[k];
    }
    if (this.#cards[l] > 0) {
      for (let i = 0; i < size; i++) if (this.#passes[l * size + i] === BEHIND) sum += count[l];
    }
    return sum;
  }

  /** Looks again at the cards that have moved, come or gone since the last count. */
  #update(): void {
    const s = this.#s;
    const { x, y, on, size, linesOf, from: { length: lines } } = s;
    const cards: number[] = [];
    const again = new Set<number>();
    for (let i = 0; i < size; i++) {
      if (x[i] === this.#x[i] && y[i] === this.#y[i] && on[i] === this.#on[i]) continue;
      [this.#x[i], this.#y[i], this.#on[i]] = [x[i], y[i], on[i]];
      cards.push(i);
      for (const l of linesOf[i]) again.add(l);
    }
    for (const l of again) {
      const drawn = s.drawn(l);
      for (let k = 0; k < lines; k++) this.#setCrossed(l, k, drawn && s.drawn(k) && !s.meet(l, k) && s.crosses(l, k));
      for (let i = 0; i < size; i++) this.#setPasses(l, i);
    }
    for (const i of cards) for (let l = 0; l < lines; l++) if (!again.has(l)) this.#setPasses(l, i);
  }

  #setCrossed(l: number, k: number, crossed: boolean): void {
    const lines = this.#crossings.length;
    const change = Number(crossed) - this.#crossed[l * lines + k];
    if (change === 0) return;
    this.#crossed[l * lines + k] = this.#crossed[k * lines + l] = Number(crossed);
    this.#crossings[l] += change;
    this.#crossings[k] += change;
  }

  #setPasses(l: number, i: number): void {
    const s = this.#s;
    let passes = CLEAR;
    if (s.on[i] === 1 && i !== s.from[l] && i !== s.to[l] && s.drawn(l) && s.hides(l, i)) {
      passes = s.isBehind(l, i) ? BEHIND : TOO_NEAR;
    }
    const at = l * s.size + i;
    this.#cards[l] += Number(passes !== CLEAR) - Number(this.#passes[at] !== CLEAR);
    this.#passes[at] = passes;
  }
}
