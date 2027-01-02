// What shows on the map's lines (#586): settings (GLOSSARY.md), one for each
// part, for every map and both layouts. A ⚠ and "collapsed" always show, and
// so do a line's colour and width.

import { Choice, ON_OFF, type OnOff } from "./choice.svelte";

/** A part of what lines say: the signatures at their ends, or something in their labels. */
export type LinePart = "signature" | "size" | "timeLeft" | "mass";

/** Which parts show. */
export type ShownParts = Readonly<Record<LinePart, boolean>>;

export const ALL_PARTS: ShownParts = { signature: true, size: true, timeLeft: true, mass: true };

const part = (key: string, label: string) =>
  new Choice<OnOff>({ key: `polarized.${key}`, label, options: ON_OFF, initial: "on" });

/** Each part's setting, in the order that Settings has them. */
export const lineParts: Readonly<Record<LinePart, Choice<OnOff>>> = {
  signature: part("lineSignature", "Signature"),
  size: part("lineSize", "Size"),
  timeLeft: part("lineTimeLeft", "Time left"),
  mass: part("lineMass", "Mass"),
};

/** The parts that show now. Reactive, as the settings are. */
export function shownParts(): ShownParts {
  return {
    signature: lineParts.signature.value === "on",
    size: lineParts.size.value === "on",
    timeLeft: lineParts.timeLeft.value === "on",
    mass: lineParts.mass.value === "on",
  };
}
