/** What stands on the lines of the test maps, and how wide that is: no map says what its connections are like, so that is made up here. */
import { unknownCardId } from "../../picture";
import type { SignaturesInto } from "../signatures";
import type { Occasion, WebMap } from "../web";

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
  return USUAL[pickedBy(id) % USUAL.length][1];
}

/** A signature's height as the app draws it. */
export const SIGNATURE_HEIGHT = 12;
/** And how wide it is there. Three of four are known, and one in 12 needs its digits. */
const KNOWN: [text: string, width: number][] = [
  ...Array(8).fill(["ABC", 25]), ["ABC-123", 50], ...Array(3).fill(["", 0]),
];

/**
 * The signatures at both ends of each connection on `map`, which keeps them
 * from step to step. The map's own say what takes an unknown system's place,
 * and are at one end at most, so these aren't from there (#806). Another
 * `seed` gives others.
 */
export function signaturesIntoOf(map: WebMap, seed = ""): SignaturesInto {
  return Object.fromEntries(map.connections.map(({ id, a, b }) => {
    const into = [a, b].flatMap((system) => {
      const [text, width] = KNOWN[pickedBy(`${id} into ${system}${seed}`) % KNOWN.length];
      return text === "" ? [] : [[system, { text, title: "", width }]];
    });
    return [id, Object.fromEntries(into)];
  }));
}

/** What the page tells the web about the lines of `map`. */
export function writtenOn(map: WebMap): Required<Pick<Occasion, "labelWidths" | "signatures">> {
  return { labelWidths: labelWidthsOf(map), signatures: signaturesIntoOf(map) };
}

/** A whole number that follows from the letters of `id`. */
function pickedBy(id: string): number {
  let h = 7;
  for (const letter of id) h = (Math.imul(h, 31) + letter.charCodeAt(0)) >>> 0;
  return Math.imul(h ^ (h >>> 13), 0x5bd1e995) >>> 0;
}
