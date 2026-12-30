/** How wide the labels on the test maps are: no map says what its connections are like, so that is made up here. */
import { unknownCardId } from "../../picture";
import type { WebMap } from "../web";

/**
 * Labels as the System panel's rows word them (#688 D23), and how wide the
 * app's styles draw them in Chromium on a Mac, in px, bold as at end of life.
 * Most holes are fresh, and one in 14 has nothing to say.
 */
const USUAL: [text: string, width: number][] = [
  ["L", 12], ["L", 12], ["L", 12], ["XL", 20], ["XL", 20], ["M", 16], ["S", 13], ["", 0],
  ["L · <50%", 52], ["XL · 3h", 42], ["L · 3h", 34], ["M · 3h · <50%", 77], ["L · 47m · <10%", 81], ["expired", 44],
];
const COLLAPSED = 55;
/** The longest there is: "⚠ XL · 23h · <50%". */
export const WIDEST = 100;
/** A label's height as the app draws it is 12 px. This is what it has room for. */
export const HEIGHT = 16;

/** The width of each label on `map`, by its line's ID. A connection keeps its label from step to step. */
export function labelWidthsOf(map: WebMap): Record<string, number> {
  const widths: Record<string, number> = {};
  for (const c of map.connections) {
    widths[c.id] = "collapsed" in c && c.collapsed ? COLLAPSED : usual(c.id);
  }
  for (const u of map.unknowns) widths[unknownCardId(u)] = usual(unknownCardId(u));
  return Object.fromEntries(Object.entries(widths).filter(([, width]) => width > 0));
}

/** One of the usual widths, picked by the letters of `id`. */
function usual(id: string): number {
  let h = 7;
  for (const letter of id) h = (Math.imul(h, 31) + letter.charCodeAt(0)) >>> 0;
  h = Math.imul(h ^ (h >>> 13), 0x5bd1e995) >>> 0;
  return USUAL[h % USUAL.length][1];
}
