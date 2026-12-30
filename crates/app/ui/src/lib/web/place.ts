/** Finds a place for each card that is new, without moving any other (#688 D4 to D8, D12). */
import { CARD, systemCardId, unknownCardId, type Point } from "../picture";
import { compare, type Chain, type WebMap } from "./cards";
import { findRoom, outward } from "./chain";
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
 * Puts the cards of `map` that aren't on sheet `s` yet on it. `chains` are the
 * whole map's, and `ids` the cards' IDs as the sheet numbers them. Takes at
 * most `most` tries, and says how many it took, and which cards were given a
 * place that was theirs already: those have to stay there.
 */
export function placeNew(
  s: Sheet, ids: readonly string[], chains: readonly Chain[], map: WebMap, previous: Remembered, most: number,
): { tries: number; fixed: ReadonlySet<number> } {
  const index = new Map(ids.map((id, i) => [id, i]));
  const put = (id: string, at: Point) => {
    const i = index.get(id)!;
    s.on[i] = 1;
    [s.x[i], s.y[i]] = [at.x, at.y];
    return i;
  };
  const hadCard = (id: string) => s.on[index.get(id)!] === 1;

  // Back to where it was, or to where the unknown system was that it turned
  // out to be: unless something else is there by now.
  const fixed = new Set<number>();
  const putIfFree = (id: string, at: Point) => {
    const i = put(id, middle(at));
    if (s.overlaps(i)) s.on[i] = 0;
    else fixed.add(i);
  };
  for (const id of ids) {
    const at = hadCard(id) ? null : placeBefore(previous, map, id);
    if (at) putIfFree(id, at);
  }
  for (const [unknown, id] of foundOut(map, previous)) {
    if (index.has(id) && !hadCard(id) && !index.has(unknown)) putIfFree(id, previous.cards[unknown]);
  }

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
  for (const c of alone) for (const id of c.cards) put(id, middle(places[id]));
  return { tries, fixed };
}

/** Puts `cards` on whole pixels, and finds new room for one that then is too near another. */
function roundOff(s: Sheet, cards: readonly number[]): number {
  for (const i of cards) [s.x[i], s.y[i]] = [Math.round(s.x[i]), Math.round(s.y[i])];
  let tries = 0;
  for (const i of cards) if (s.overlaps(i)) tries += findRoom(s, i);
  return tries;
}

/**
 * The unknown systems of `previous` that have become known, with the system
 * each turned out to be: the far end of the connection that claims its
 * signature (D4). By connection ID, should several claim one.
 */
export function foundOut(map: WebMap, previous: Remembered): [unknown: string, system: string][] {
  return [...map.connections].sort((p, q) => compare(p.id, q.id)).flatMap((c) =>
    ([[c.a, c.a_wormhole, c.b], [c.b, c.b_wormhole, c.a]] as const).flatMap(([system, { sig_id }, far]): [string, string][] => {
      if (sig_id === null) return [];
      const unknown = unknownCardId({ system, sig_id });
      return Object.hasOwn(previous.cards, unknown) ? [[unknown, systemCardId(far)]] : [];
    }));
}
