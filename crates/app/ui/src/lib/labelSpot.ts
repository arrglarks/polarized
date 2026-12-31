/**
 * Where the tree puts a line's label on its curve (#255): next to the card
 * at its label end (the end with fewer lines, see `LabelEnd`), so the labels
 * of a hub's fan spread out with its lines, or in the middle when it has
 * none. Top to bottom (#447), where a label is as wide as a card, some lines
 * get a spot of their own instead (`clearSpot`, `packedSpot`).
 */
import { bezier, type Ends, type Side } from "./bezier";
import { pointsOn } from "./lineRoute";
import type { Box, LabelSpot, Point } from "./picture";

/** Along the line, between the card and its label's near edge, in px. */
export const LABEL_GAP = 16;

/** The most room a label takes, in px. */
export const LABEL_BOX = { width: 180, height: 16 } as const;

/** Points the line is cut into to measure along it. */
const STEPS = 64;

/**
 * The end of a line its label sits at (#255): the one whose card has fewer
 * lines, so labels spread out with a hub's fan instead of piling up by it.
 * `null` (the same number at both ends) keeps it in the middle.
 */
export type LabelEnd = "source" | "target" | null;

/**
 * The label's spot on the line from `ends`. At an end the label's near edge
 * is `LABEL_GAP` along the line from that card (but never past the middle),
 * and it reaches back along the line, away from the card. With `null` it is
 * centred on the middle.
 */
export function labelSpot(ends: Ends, end: LabelEnd): LabelSpot {
  if (end === null) return centred(pointsOn(bezier(ends), 2)[1]);
  const points = pointsOn(bezier(ends), STEPS);
  // Walk in from the label end.
  if (end === "target") points.reverse();
  const steps = points.slice(1).map((p, i) => Math.hypot(p.x - points[i].x, p.y - points[i].y));
  const length = steps.reduce((a, b) => a + b, 0);
  let left = Math.min(LABEL_GAP, length / 2);
  let at = points[points.length - 1];
  for (let i = 0; i < steps.length; i++) {
    if (left <= steps[i]) {
      const f = steps[i] === 0 ? 0 : left / steps[i];
      const [a, b] = [points[i], points[i + 1]];
      at = { x: a.x + (b.x - a.x) * f, y: a.y + (b.y - a.y) * f };
      break;
    }
    left -= steps[i];
  }
  return { ...at, shift: AWAY[end === "source" ? ends.sourceSide : ends.targetSide] };
}

/** A label's spot with the label centred on `p`. */
export function centred(p: Point): LabelSpot {
  return { ...p, shift: [0, 0] };
}

/** The box of a label at `spot`, as big as a label gets. */
export function labelBox({ x, y, shift }: LabelSpot): Box {
  const { width, height } = LABEL_BOX;
  const [left, top] = [x + (shift[0] / 100 - 0.5) * width, y + (shift[1] / 100 - 0.5) * height];
  return [left, top, left + width, top + height];
}

/** Finds a label on the line from `ends`, which leaves a card's bottom, a spot
 * clear of every box in `taken`. `null` if it knows none. */
export type FindSpot = (ends: Ends, taken: readonly Box[]) => LabelSpot | null;

/** As near the line's middle as it can be, or else under the card the line
 * leaves, below any label there. */
export const clearSpot: FindSpot = (ends, taken) => {
  const points = pointsOn(bezier(ends), STEPS);
  const middle = STEPS / 2;
  const outwards = points
    .map((p, i) => ({ p, off: Math.abs(i - middle) }))
    .sort((a, b) => a.off - b.off)
    .map(({ p }) => p);
  const under = [0, 1, 2, 3].map((row) => ({
    x: ends.source.x,
    y: ends.source.y + (row + 0.5) * (LABEL_BOX.height + 1),
  }));
  return firstClear([...outwards, ...under].map(centred), taken);
};

/**
 * As near the line's end as it can be, for many labels between two rows of
 * cards (#724): placed from there up, more of them fit than from the middle,
 * and a hub's lines are furthest apart there. If the label can't be centred
 * on the line, it starts or ends at it.
 */
export const packedSpot: FindSpot = (ends, taken) => {
  const points = pointsOn(bezier(ends), STEPS).reverse();
  const beside = points.flatMap((p): LabelSpot[] => [
    { ...p, shift: [-50, 0] },
    { ...p, shift: [50, 0] },
  ]);
  return firstClear([...points.map(centred), ...beside], taken);
};

/** The first of `spots` where a label is clear of every box in `taken`. */
function firstClear(spots: readonly LabelSpot[], taken: readonly Box[]): LabelSpot | null {
  return spots.find((spot) => !coversAny(labelBox(spot), taken)) ?? null;
}

/** Whether `box` and any of `others` overlap. */
export function coversAny([left, top, right, bottom]: Box, others: readonly Box[]): boolean {
  return others.some(([l, t, r, b]) => left < r && l < right && top < b && t < bottom);
}

/** Which way a label reaches from a card's side: out from it, along the line. */
const AWAY: Record<Side, [number, number]> = {
  left: [-50, 0],
  right: [50, 0],
  top: [0, -50],
  bottom: [0, 50],
};
