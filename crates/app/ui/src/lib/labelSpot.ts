/**
 * Where the tree puts a line's label on its curve (#255): next to the card
 * at its label end (the end with fewer lines, see `LabelEnd`), so the labels
 * of a hub's fan spread out with its lines, or in the middle when it has
 * none. Top to bottom (#447), where a label is as wide as a card, some lines
 * get a spot of their own instead (`clearSpot`).
 */
import { bezier, type Ends, type Side } from "./bezier";
import type { LabelSpot, Point } from "./picture";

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
  if (end === null) return centred(middle(ends));
  const points = pointsAlong(ends);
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

/** A box on the map: its left, top, right and bottom edges. */
export type Box = readonly [left: number, top: number, right: number, bottom: number];

/** The box of a label centred on `(x, y)`, as big as a label gets. */
export function labelBox({ x, y }: Point): Box {
  const [w, h] = [LABEL_BOX.width / 2, LABEL_BOX.height / 2];
  return [x - w, y - h, x + w, y + h];
}

/**
 * Where a label centred on the line from `ends`, which leaves a card's
 * bottom, is clear of every box in `taken`: as near the line's middle as it
 * can be, or else under the card the line leaves, below any label there.
 * The middle itself when there is no such place.
 */
export function clearSpot(ends: Ends, taken: readonly Box[]): Point {
  const points = pointsAlong(ends);
  const middle = STEPS / 2;
  const outwards = points
    .map((p, i) => ({ p, off: Math.abs(i - middle) }))
    .sort((a, b) => a.off - b.off)
    .map(({ p }) => p);
  const under = [0, 1, 2, 3].map((row) => ({
    x: ends.source.x,
    y: ends.source.y + (row + 0.5) * (LABEL_BOX.height + 1),
  }));
  const clear = (p: Point) => {
    const [left, top, right, bottom] = labelBox(p);
    return !taken.some(([l, t, r, b]) => left < r && l < right && top < b && t < bottom);
  };
  return [...outwards, ...under].find(clear) ?? points[middle];
}

/** Which way a label reaches from a card's side: out from it, along the line. */
const AWAY: Record<Side, [number, number]> = {
  left: [-50, 0],
  right: [50, 0],
  top: [0, -50],
  bottom: [0, 50],
};

/** The middle of the line from `ends`. */
function middle(ends: Ends): Point {
  const { from, curves } = bezier(ends);
  const [{ c1, c2, to }] = curves;
  return {
    x: from.x * 0.125 + c1.x * 0.375 + c2.x * 0.375 + to.x * 0.125,
    y: from.y * 0.125 + c1.y * 0.375 + c2.y * 0.375 + to.y * 0.125,
  };
}

/** Points along the line from `ends`, from source to target. */
function pointsAlong(ends: Ends): Point[] {
  const { from, curves } = bezier(ends);
  const [{ c1, c2, to }] = curves;
  const points: Point[] = [];
  for (let i = 0; i <= STEPS; i++) {
    const t = i / STEPS;
    const u = 1 - t;
    const [a, b, c, d] = [u * u * u, 3 * u * u * t, 3 * u * t * t, t * t * t];
    points.push({
      x: a * from.x + b * c1.x + c * c2.x + d * to.x,
      y: a * from.y + b * c1.y + c * c2.y + d * to.y,
    });
  }
  return points;
}
