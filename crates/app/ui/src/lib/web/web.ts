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
import { forgetPlaces, remember, withGone, type Memory, type Remembered } from "./memory";
import { placeSignatures, type SignaturesInto } from "./signatures";
import { addToRows, isSingle, stack } from "./stack";
import { isBetter, mirrored } from "./tidyUp";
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
   * what is connected, and their signatures on how wide those are as well
   * (#806). Their labels also depend on where they were (D23), unless the
   * member has lines show something else since (#586).
   */
  lines: PictureLine[];
  /** `Written.partsKey`, as its labels were placed for it. */
  partsKey: string;
  /**
   * Where each card that is new was put before any other card moved, and each
   * of a chain without a home that moved to its new connection (D11): with
   * those, the picture before is what the rules compare this one with (R3, R4).
   */
  placed: Record<string, Point>;
  /** The work it took, in tries (D3). */
  tries: number;
  /** Whether this is the tidy up that was asked for: `false` if it found nothing better (D47), and for any other picture. */
  tidiedUp: boolean;
  /** Whether it was drawn from scratch: its places have nothing to do with those of the picture before. */
  fromScratch: boolean;
}

/** Most tries for a first drawing (D3). */
const MOST_TRIES = 250_000;

/** What stands on the map's lines, as far as it takes room there. Only the page knows that. */
export interface Written {
  /**
   * How wide each line's label is on the page, in px, by the line's ID (D22):
   * only the page can measure text. A line that shows no label is left out,
   * and still gets a spot, for when time gives it one.
   */
  labelWidths: LabelWidths;
  /**
   * The signatures to show on the lines, and how wide each is on the page
   * (#806). `map` has them as well, but not whether their first letters are
   * enough: that depends on signatures it leaves out.
   */
  signatures: SignaturesInto;
  /**
   * Which parts of all this the member has lines show, as text (#586). What is
   * switched off isn't in the rest. With others than in the picture
   * before, every label is placed again: otherwise labels would stay out of
   * the way of what no longer shows, or in the way of what does now.
   */
  partsKey: string;
}

/** What the map itself doesn't say about an update. */
export interface Occasion extends Partial<Written> {
  /**
   * The map wasn't shown as a web since `previous`: the app was closed, or
   * showed another map or the tree. Only then may an update that brings much
   * draw the map from scratch, homes included (D32).
   */
  away?: boolean;
  /**
   * Draws everything from scratch, whatever `previous` looks like, unless that
   * makes the picture worse or changes nothing (D46, D47). `Picture.tidiedUp`
   * says which. What has changed since `previous` is in the picture either way.
   */
  tidyUp?: boolean;
  /**
   * Undoes a tidy up: the picture there was before it, whole, as `web` gave
   * it. That is what the next picture goes on from, with all that has changed
   * since as one update (D52). `previous` is still the current picture.
   */
  undoTidyUp?: Remembered;
}

/** The picture of `map` that follows `previous`, or a first drawing if there is none. */
export function web(previous: Remembered | null, map: WebMap, occasion: Occasion = {}): Picture {
  const { away = false, labelWidths = {}, signatures = {}, partsKey = "", tidyUp = false, undoTidyUp } = occasion;
  if (undoTidyUp && previous !== null) {
    const next = web(undoTidyUp, map, { away, labelWidths, signatures, partsKey });
    return { ...next, gone: withGone(next.gone, previous, map) };
  }
  const chains = chainsOf(map);
  const linesOf = (cards: Picture["cards"], before: Remembered | null) => {
    const lines = placeSignatures(drawLines(chains, cards), cards, signatures);
    return placeLabels(lines, cards, labelWidths, signatures, before?.partsKey === partsKey ? before : null);
  };
  const anew = (before: Picture["cards"] = {}): Picture => {
    const next = fromScratch(chains, before);
    // Places in the earlier picture mean nothing in this one.
    const memory = remember(previous && forgetPlaces(previous), map, Object.keys(next.cards));
    return { ...next, lines: linesOf(next.cards, null), partsKey, ...memory, tidiedUp: false, fromScratch: true };
  };
  if (previous === null || isAnother(previous, map, chains, away)) return anew();

  const next = update(previous, map, chains);
  const kept: Picture = {
    ...next, lines: linesOf(next.cards, previous), partsKey, ...remember(previous, map, Object.keys(next.cards)),
    tidiedUp: false, fromScratch: false,
  };
  if (!tidyUp) return kept;
  const tidy = anew(previous.cards);
  const tries = kept.tries + tidy.tries;
  return isBetter(tidy, kept) ? { ...tidy, tries, tidiedUp: true } : { ...kept, tries };
}

/**
 * Chains stacked top to bottom, and single systems in rows below them (D7,
 * D12). Chains with cards that were there `before` are mirrored to suit those.
 */
function fromScratch(
  chains: readonly Chain[], before: Picture["cards"],
): Pick<Picture, "cards" | "placed" | "tries" | "unfolded"> {
  const stacked = chains.filter((c) => !isSingle(c));
  const { places, tries } = stack(stacked, 0, MOST_TRIES);
  const cards = mirrored(stacked, places, before);
  addToRows(chains.filter(isSingle).map((c) => c.cards[0]), [], cards);
  return { cards, placed: { ...cards }, tries, unfolded: [] };
}
