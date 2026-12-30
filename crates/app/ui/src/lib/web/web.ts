/**
 * The web: the layout in which chains grow from their home in every direction,
 * with as few crossing lines as possible (GLOSSARY "Web", #688).
 *
 * One pure function from the previous picture and the map as shown to the next
 * picture. The same input gives the same picture on every machine (R5), so
 * nothing in this folder may read the time, use chance without a fixed seed,
 * or call a function of `Math` that engines round differently (D2). It knows
 * nothing of the DOM, a worker or Svelte Flow (D27).
 */
import { CARD, type Position } from "../layout";
import { chainsOf, type Chain, type WebMap } from "./cards";
import { drawChain } from "./chain";
import { FLAT, SPAN } from "./sheet";

export type { WebMap } from "./cards";

/** Plain data, so that it can be sent to a worker and saved. */
export interface Picture {
  /** Top-left corner of each card, by its ID (`Chain.cards`), in whole pixels. */
  cards: Record<string, Position>;
  /** The work it took, in tries (D3). */
  tries: number;
}

/** Most tries for a first drawing (D3). */
const MOST_TRIES = 250_000;
/** Between cards of different chains, single systems included (D8). */
const CHAIN_GAP = 90;
/** Single systems per row (D12). */
const ROW_LENGTH = 6;

/** The picture of `map` that follows `previous`, or a first drawing if there is none. */
export function web(previous: Picture | null, map: WebMap): Picture {
  // Updates that keep to the previous picture come with #694. Until then
  // every map is drawn from scratch.
  void previous;
  return fromScratch(map);
}

/** Chains stacked top to bottom, and single systems in rows below them (D7, D12). */
function fromScratch(map: WebMap): Picture {
  const cards: Record<string, Position> = {};
  const all = chainsOf(map);
  const isSingle = (c: Chain) => c.cards.length === 1 && c.home === null;
  const chains = all.filter((c) => !isSingle(c));
  const size = chains.reduce((sum, c) => sum + c.cards.length, 0);
  let tries = 0;
  let top = 0;
  for (const chain of chains) {
    const drawn = drawChain(chain, Math.floor((MOST_TRIES * chain.cards.length) / size));
    tries += drawn.tries;
    // A home without a connection gets the room its first neighbours will want.
    const room = chain.cards.length === 1 ? { x: SPAN, y: SPAN / FLAT } : { x: 0, y: 0 };
    const left = Math.min(...drawn.middles.map((p) => p.x)) - room.x;
    const high = Math.min(...drawn.middles.map((p) => p.y)) - room.y;
    chain.cards.forEach((id, i) => {
      cards[id] = { x: drawn.middles[i].x - left, y: drawn.middles[i].y - high + top };
    });
    const low = Math.max(...drawn.middles.map((p) => p.y)) + room.y;
    top += low - high + CARD.height + CHAIN_GAP;
  }
  all.filter(isSingle).forEach((c, i) => {
    const column = i % ROW_LENGTH;
    cards[c.cards[0]] = {
      x: column * (CARD.width + CHAIN_GAP),
      y: top + ((i - column) / ROW_LENGTH) * (CARD.height + CHAIN_GAP),
    };
  });
  return { cards, tries };
}
