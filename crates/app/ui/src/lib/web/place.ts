/** Finds a place for each card that is new, without moving any other (#688 D4 to D8, D12). */
import { foundOut, type Found } from "../foundOut";
import { CARD, type Point } from "../picture";
import type { Chain, WebMap } from "./cards";
import { findRoom, outward, roundOff } from "./chain";
import { placeBefore, type Remembered } from "./memory";
import { untangle } from "./search";
import type { Sheet } from "./sheet";
import { addToRows, below, isSingle, stack, type Places } from "./stack";

/** Tries per card that is new beside others, once each has a place. */
const TRIES = 500;

/** The middle of a card at `p`, and back. */
export const middle = (p: Point): Point => ({ x: p.x + CARD.width / 2, y: p.y + CARD.height / 2 });
export const corner = (p: Point): Point => ({ x: p.x - CARD.width / 2, y: p.y - CARD.height / 2 });

/**
 * Puts the new cards of `map` that have a place already on sheet `s`: back to
 * where they were, or to where the unknown system was that they turned out to
 * be, unless something else is there by now. `ids` are the cards' IDs as the
 * sheet numbers them. Says which cards those are: they have to stay there.
 */
export function placeAsBefore(s: Sheet, ids: readonly string[], map: WebMap, previous: Remembered): Set<number> {
  const index = new Map(ids.map((id, i) => [id, i]));
  const hadCard = (id: string) => s.on[index.get(id)!] === 1;
  const fixed = new Set<number>();
  const putIfFree = (id: string, at: Point) => {
    const i = index.get(id)!;
    put(s, i, middle(at));
    if (s.overlaps(i)) s.on[i] = 0;
    else fixed.add(i);
  };
  for (const id of ids) {
    const at = hadCard(id) ? null : placeBefore(previous, map, id);
    if (at) putIfFree(id, at);
  }
  for (const { unknown, system } of foundSince(previous, map)) {
    if (index.has(system) && !hadCard(system) && !index.has(unknown)) putIfFree(system, previous.cards[unknown]);
  }
  return fixed;
}

/**
 * Finds a place for the cards that aren't on sheet `s` yet. `chains` are the
 * whole map's. Takes at most `most` tries, and says how many it took.
 */
export function placeNew(s: Sheet, ids: readonly string[], chains: readonly Chain[], most: number): number {
  const index = new Map(ids.map((id, i) => [id, i]));
  const hadCard = (id: string) => s.on[index.get(id)!] === 1;

  // Beside what they hang on.
  const added = outward(s);
  let tries = 0;
  for (const i of added) tries += findRoom(s, i);
  // What is on its own goes below, and may take what is left of the tries.
  const alone = chains.filter((c) => c.cards.every((id) => !hadCard(id)));
  const large = alone.filter((c) => !isSingle(c));
  const spare = Math.max(0, most - tries);
  const search = Math.min(TRIES * added.length, large.length > 0 ? Math.floor(spare / 2) : spare);
  untangle(s, added, search, 1, 7);
  tries += search;
  tries += roundOff(s, added);

  const places: Places = {};
  ids.forEach((id, i) => {
    if (s.on[i] === 1) places[id] = corner({ x: s.x[i], y: s.y[i] });
  });
  const stacked = stack(large, below(places), Math.max(0, most - tries));
  tries += stacked.tries;
  Object.assign(places, stacked.places);
  const singles = chains.filter(isSingle).map((c) => c.cards[0]);
  addToRows(singles.filter((id) => !hadCard(id)), singles.filter(hadCard), places);
  for (const c of alone) for (const id of c.cards) put(s, index.get(id)!, middle(places[id]));
  return tries;
}

function put(s: Sheet, i: number, at: Point): void {
  s.on[i] = 1;
  [s.x[i], s.y[i]] = [at.x, at.y];
}

/** The unknown systems of `previous` that have become known (D4). */
export function foundSince(previous: Remembered, map: WebMap): Found[] {
  return foundOut(map.connections, (unknown) => Object.hasOwn(previous.cards, unknown));
}
