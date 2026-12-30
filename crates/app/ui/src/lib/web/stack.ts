/** Puts whole chains and single systems below what is there (#688 D7, D12). */
import { CARD, type Point } from "../picture";
import type { Chain } from "./cards";
import { drawChain } from "./chain";
import { CHAIN_GAP, FLAT, SPAN } from "./sheet";

/** Single systems per row (D12). */
const ROW_LENGTH = 6;
const COLUMN = CARD.width + CHAIN_GAP;
const ROW = CARD.height + CHAIN_GAP;

/** Top-left corners of cards, by their IDs. */
export type Places = Record<string, Point>;

/** Whether `c` is a single system, which goes in a row. A home without a connection isn't one. */
export function isSingle(c: Chain): boolean {
  return c.cards.length === 1 && c.home === null;
}

/**
 * Draws `chains` from scratch, stacked top to bottom from `top` on. At most
 * `most` tries, and says how many it took.
 */
export function stack(chains: readonly Chain[], top: number, most: number): { places: Places; tries: number } {
  const places: Places = {};
  const size = chains.reduce((sum, c) => sum + c.cards.length, 0);
  let tries = 0;
  for (const chain of chains) {
    const drawn = drawChain(chain, Math.floor((most * chain.cards.length) / size));
    tries += drawn.tries;
    // A home without a connection gets the room its first neighbours will want.
    const room = chain.cards.length === 1 ? { x: SPAN, y: SPAN / FLAT } : { x: 0, y: 0 };
    const left = Math.min(...drawn.middles.map((p) => p.x)) - room.x;
    const high = Math.min(...drawn.middles.map((p) => p.y)) - room.y;
    chain.cards.forEach((id, i) => {
      places[id] = { x: drawn.middles[i].x - left, y: drawn.middles[i].y - high + top };
    });
    const low = Math.max(...drawn.middles.map((p) => p.y)) + room.y;
    top += low - high + ROW;
  }
  return { places, tries };
}

/** Where the next chain below `places` starts. */
export function below(places: Places): number {
  const all = Object.values(places);
  return all.length === 0 ? 0 : Math.max(...all.map((p) => p.y)) + ROW;
}

/**
 * Gives each of `singles` the first free spot in the rows of six (D12). The
 * rows are where `there`, the single systems already on the map, stand below
 * every chain; without any they start below everything in `places`. One that
 * isn't below is no row: it was a chain's leftmost card until its connection
 * went (D9), or a chain has grown past it. Adds the spots to `places`.
 */
export function addToRows(singles: readonly string[], there: readonly string[], places: Places): void {
  if (singles.length === 0) return;
  const single = new Set(there);
  const low = Math.max(-Infinity, ...Object.keys(places).filter((id) => !single.has(id)).map((id) => places[id].y + CARD.height));
  const rows = there.map((id) => places[id])
    .filter((p) => p.y >= low && p.x >= 0 && p.x < ROW_LENGTH * COLUMN && p.x % COLUMN === 0);
  const top = rows.length > 0 ? Math.min(...rows.map((p) => p.y)) : below(places);
  const taken = Object.values(places);
  const isFree = (x: number, y: number) => !taken.some((p) => {
    const dx = Math.max(0, Math.abs(p.x - x) - CARD.width), dy = Math.max(0, Math.abs(p.y - y) - CARD.height);
    return dx * dx + dy * dy < CHAIN_GAP * CHAIN_GAP;
  });
  let spot = 0;
  for (const id of singles) {
    let [x, y] = [0, 0];
    do {
      x = (spot % ROW_LENGTH) * COLUMN;
      y = top + Math.floor(spot / ROW_LENGTH) * ROW;
      spot++;
    } while (!isFree(x, y));
    places[id] = { x, y };
    taken.push(places[id]);
  }
}
