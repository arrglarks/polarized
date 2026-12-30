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
import type { PictureLine, Point } from "../picture";
import { chainsOf, type Chain, type WebMap } from "./cards";
import { placeLabels, type LabelWidths } from "./labels";
import { drawLines } from "./lines";
import { forgetPlaces, remember, type Memory, type Remembered } from "./memory";
import { addToRows, isSingle, stack } from "./stack";
import { isAnother, update } from "./update";

export type { WebMap } from "./cards";

/**
 * Plain data, so that it can be sent to a worker and saved. The next picture
 * goes on from `cards` and what `Memory` holds; the rest says how this one
 * came about.
 */
export interface Picture extends Memory {
  /** Top-left corner of each card, by its ID (`Chain.cards`), in whole pixels. */
  cards: Record<string, Point>;
  /**
   * Every line, by its ID. They depend on nothing but the cards' places and
   * what is connected. Their labels also depend on where they were (D23).
   */
  lines: PictureLine[];
  /**
   * Where each card that is new was put before any other card moved, and each
   * of a chain without a home that moved to its new connection (D11): with
   * those, the picture before is what the rules compare this one with (R3, R4).
   */
  placed: Record<string, Point>;
  /** The work it took, in tries (D3). */
  tries: number;
}

/** Most tries for a first drawing (D3). */
const MOST_TRIES = 250_000;

/** What the map itself doesn't say about an update. */
export interface Occasion {
  /**
   * The map wasn't shown as a web since `previous`: the app was closed, or
   * showed another map or the tree. Only then may an update that brings much
   * draw the map from scratch, homes included (D32).
   */
  away?: boolean;
  /**
   * How wide each line's label is on the page, in px, by the line's ID (D22):
   * only the page can measure text. A line that shows no label is left out,
   * and still gets a spot, for when time gives it one.
   */
  labelWidths?: LabelWidths;
}

/** The picture of `map` that follows `previous`, or a first drawing if there is none. */
export function web(
  previous: Remembered | null, map: WebMap, { away = false, labelWidths = {} }: Occasion = {},
): Picture {
  const chains = chainsOf(map);
  const linesOf = (cards: Picture["cards"], before: Remembered | null) =>
    placeLabels(drawLines(chains, cards), cards, labelWidths, before);
  if (previous !== null && !isAnother(previous, map, chains, away)) {
    const next = update(previous, map, chains);
    return { ...next, lines: linesOf(next.cards, previous), ...remember(previous, map, Object.keys(next.cards)) };
  }
  const next = fromScratch(chains);
  // Places in the earlier picture mean nothing in this one.
  const memory = remember(previous && forgetPlaces(previous), map, Object.keys(next.cards));
  return { ...next, lines: linesOf(next.cards, null), ...memory };
}

/** Chains stacked top to bottom, and single systems in rows below them (D7, D12). */
function fromScratch(chains: readonly Chain[]): Pick<Picture, "cards" | "placed" | "tries" | "unfolded"> {
  const { places, tries } = stack(chains.filter((c) => !isSingle(c)), 0, MOST_TRIES);
  addToRows(chains.filter(isSingle).map((c) => c.cards[0]), [], places);
  return { cards: places, placed: { ...places }, tries, unfolded: [] };
}
