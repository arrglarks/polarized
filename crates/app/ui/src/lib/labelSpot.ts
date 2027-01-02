/**
 * Where the tree puts a line's label on its curve (#255): next to the card
 * at its label end (the end with fewer lines, see `LabelEnd`), so the labels
 * of a hub's fan spread out with its lines, or in the middle when it has
 * none. Left to right it stays behind a signature at the line's target (#805).
 * Top to bottom (#447), where a label would cover its neighbours, some lines get
 * a spot of their own instead (`clearSpot`, `packedSpot`).
 */
import { bezier, type Ends, type Side } from "./bezier";
import { between, distance, pointsOn } from "./lineRoute";
import type { Box, LabelSpot, Point } from "./picture";

/** Along the line, between the card and its label's near edge, in px. */
export const LABEL_GAP = 16;

/** The most room a label takes, in px. */
export const LABEL_BOX = { width: 112, height: 16 } as const;

/** How wide a label gets without a ⚠, in px. */
const USUAL_WIDTH = 90;

/** Between a signature and the label behind it, in px. */
const SIGNATURE_GAP = 8;

/** The least there is between a label and what is next to it on its line, in px. */
const LEAST_GAP = 2;

/** The room a leading signature written as `text` takes, in px: in bold
 * monospace, 10 px high, with the padding of a label. */
export function signatureSize(text: string): { width: number; height: number } {
  return { width: Math.ceil(text.length * 6.2) + 6, height: 12 };
}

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
 *
 * `signature` is the size of a leading signature at the line's target, left to
 * right (#805). The label keeps to the rest of the line. Where that is short,
 * the label is nearer to what is at its end, so that it clears the other one.
 */
export function labelSpot(ends: Ends, end: LabelEnd, signature?: { width: number; height: number }): LabelSpot {
  if (end === null && !signature) return centred(pointsOn(bezier(ends), 2)[1]);
  const points = pointsOn(bezier(ends), STEPS);
  const length = points.slice(1).reduce((sum, p, i) => sum + distance(p, points[i]), 0);
  const free = length - (signature?.width ?? 0);
  if (end === null) return centred(pointAt(points, free / 2));
  const shift = AWAY[end === "source" ? ends.sourceSide : ends.targetSide];
  // Walk in from the label end.
  if (end === "target") points.reverse();
  const spotAt = (far: number) => ({ ...pointAt(points, Math.min(far, length / 2)), shift });
  if (!signature) return spotAt(LABEL_GAP);
  const gap = (most: number) => Math.min(most, Math.max(LEAST_GAP, free - LEAST_GAP - USUAL_WIDTH));
  if (end === "source") return spotAt(gap(LABEL_GAP));
  let far = signature.width + gap(SIGNATURE_GAP);
  // A line between two cards of one column turns back over the signature.
  const { x, y } = ends.target;
  const box = boxAt({ x, y, shift }, signature);
  while (far < length / 2 && coversAny(labelBox(spotAt(far)), [box])) far++;
  return spotAt(far);
}

/** The spot `far` px along the way through `points`. */
function pointAt(points: readonly Point[], far: number): Point {
  let left = far;
  for (let i = 1; i < points.length; i++) {
    const step = distance(points[i - 1], points[i]);
    if (left <= step) return between(points[i - 1], points[i], step === 0 ? 0 : left / step);
    left -= step;
  }
  return points[points.length - 1];
}

/** A label's spot with the label centred on `p`. */
export function centred(p: Point): LabelSpot {
  return { ...p, shift: [0, 0] };
}

/** The box of a label at `spot`, as big as a label gets. */
export function labelBox(spot: LabelSpot): Box {
  return boxAt(spot, LABEL_BOX);
}

/** The box of something of this size at `spot`. */
export function boxAt({ x, y, shift }: LabelSpot, { width, height }: { width: number; height: number }): Box {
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
