/** After what is new has a place: moves cards that were there, only to undo faults (#688 D1). */
import { untangle, unknot, type Held } from "./search";
import type { Sheet } from "./sheet";

/** At most this many goes, each of so many tries (D3). */
const ROUNDS = 10;
const TRIES = 12_000;
/** Of those, at most this many go to getting rid of crossings at any price first. */
const UNKNOT = 2000;
/** How much worse a picture may get for a while, at first: four strengths, by turns. */
const HEAT = [4, 8, 12, 16];
/** The rules' limits (R4): cards moved per fault undone, and of all that were there. */
const PER_FAULT = 5;
const SHARE = 0.15;
const ALWAYS = 8;
/** With so few cards moved it is good enough, once there is no fault (D3). */
const FEW = 6;

/**
 * Undoes faults on `s` by moving `loose` cards, within R2 to R4. `was` are the
 * cards that were there before the update, which stand where they stood. Takes
 * at most `most` tries, and says how many it took.
 */
export function settle(s: Sheet, loose: readonly number[], was: readonly number[], most: number): number {
  const first = s.faults();
  if (first === 0) return 0;
  const start = s.copy();
  const held: Held = {
    was: new Uint8Array(s.size),
    x: start.x,
    y: start.y,
    most: Math.min(PER_FAULT * first, Math.max(ALWAYS, Math.floor(SHARE * was.length))),
  };
  for (const i of was) held.was[i] = 1;
  const moved = () => loose.filter((i) => held.was[i] === 1 && (s.x[i] !== held.x[i] || s.y[i] !== held.y[i]));

  let best = { at: start, faults: first, moved: 0, worth: worth(first, 0, s.cost(loose)) };
  let tries = 0;
  const goBack = () => {
    const cards = moved();
    tries += cards.length;
    putBack(s, cards, held);
  };
  for (let n = 0; n < ROUNDS && !(best.faults === 0 && best.moved < FEW); n++) {
    // Putting cards back takes a try each, up to twice a round.
    if (tries + TRIES + 2 * was.length > most) break;
    // By turns: from where the cards were; from there but with fewer
    // crossings, moving whatever that takes; and the same from the best so far.
    s.restore(n % 3 === 2 ? best.at : start);
    let left = TRIES;
    if (n % 3 > 0) {
      left -= unknot(s, loose, UNKNOT, 50 + n);
      goBack();
    }
    untangle(s, loose, left, HEAT[n % HEAT.length], 11 + n, held);
    tries += TRIES;
    for (const i of loose) [s.x[i], s.y[i]] = [Math.round(s.x[i]), Math.round(s.y[i])];
    goBack();
    const [faults, many] = [s.faults(), moved().length];
    if (many > Math.min(held.most, PER_FAULT * (first - faults))) continue;
    if (loose.some((i) => s.overlaps(i))) continue;
    const now = worth(faults, many, s.cost(loose));
    if (now < best.worth) best = { at: s.copy(), faults, moved: many, worth: now };
  }
  s.restore(best.at);
  return tries;
}

/** What to compare two pictures by: faults first, then cards moved, then the rest. */
function worth(faults: number, moved: number, cost: number): number {
  return 100_000 * faults + 200 * moved + cost;
}

/** Puts cards back where they were as long as that leaves no more faults. */
function putBack(s: Sheet, moved: readonly number[], held: Held): void {
  let left = s.faults();
  for (const i of moved) {
    const [x, y] = [s.x[i], s.y[i]];
    [s.x[i], s.y[i]] = [held.x[i], held.y[i]];
    const now = s.overlaps(i) ? Infinity : s.faults();
    if (now <= left) left = now;
    else [s.x[i], s.y[i]] = [x, y];
  }
}
