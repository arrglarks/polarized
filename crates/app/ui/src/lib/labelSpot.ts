/**
 * Where a line's label goes on its curve (#255): next to the card at its
 * label end (the end with fewer lines, see `LabelEnd`), so the labels of a
 * hub's fan spread out with its lines, or in the middle when it has none.
 */
import { getBezierPath, Position } from "@xyflow/svelte";
import type { LabelEnd } from "./flow";

/** Along the line, between the card and its label's near edge, in px. */
export const LABEL_GAP = 16;

/** The curvature Svelte Flow's `getBezierPath` draws with by default. */
const CURVATURE = 0.25;

/** Points the line is cut into to measure along it. */
const STEPS = 64;

type Ends = {
  sourceX: number;
  sourceY: number;
  sourcePosition: Position;
  targetX: number;
  targetY: number;
  targetPosition: Position;
};

/**
 * The label's anchor on the line from `ends`, drawn as `getBezierPath`
 * draws it, and `shift`: how far to move the label off its anchor, in
 * percent of its own width and height. At `end` the label's near edge is
 * `LABEL_GAP` along the line from that card (but never past the middle),
 * and it reaches back along the line, away from the card. With no `end` it
 * is centred on the middle.
 */
export function labelSpot(
  ends: Ends,
  end: LabelEnd,
): { x: number; y: number; shift: [number, number] } {
  if (end === null) {
    const [, x, y] = getBezierPath(ends);
    return { x, y, shift: [0, 0] };
  }
  const points = curve(ends);
  // Walk in from the label end.
  if (end === "target") points.reverse();
  const steps = points
    .slice(1)
    .map((p, i) => Math.hypot(p[0] - points[i][0], p[1] - points[i][1]));
  const length = steps.reduce((a, b) => a + b, 0);
  let left = Math.min(LABEL_GAP, length / 2);
  let at = points[points.length - 1];
  for (let i = 0; i < steps.length; i++) {
    if (left <= steps[i]) {
      const f = steps[i] === 0 ? 0 : left / steps[i];
      const [a, b] = [points[i], points[i + 1]];
      at = [a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f];
      break;
    }
    left -= steps[i];
  }
  const side = end === "source" ? ends.sourcePosition : ends.targetPosition;
  return { x: at[0], y: at[1], shift: AWAY[side] };
}

/** Which way a label reaches from a card's side: out from it, along the line. */
const AWAY: Record<Position, [number, number]> = {
  [Position.Left]: [-50, 0],
  [Position.Right]: [50, 0],
  [Position.Top]: [0, -50],
  [Position.Bottom]: [0, 50],
};

/** Points along the line from source to target, as `getBezierPath` draws it. */
function curve(e: Ends): [number, number][] {
  const [c1x, c1y] = control(
    e.sourcePosition,
    [e.sourceX, e.sourceY],
    [e.targetX, e.targetY],
  );
  const [c2x, c2y] = control(
    e.targetPosition,
    [e.targetX, e.targetY],
    [e.sourceX, e.sourceY],
  );
  const points: [number, number][] = [];
  for (let i = 0; i <= STEPS; i++) {
    const t = i / STEPS;
    const u = 1 - t;
    const [a, b, c, d] = [u * u * u, 3 * u * u * t, 3 * u * t * t, t * t * t];
    points.push([
      a * e.sourceX + b * c1x + c * c2x + d * e.targetX,
      a * e.sourceY + b * c1y + c * c2y + d * e.targetY,
    ]);
  }
  return points;
}

/** A Bézier control point, as Svelte Flow's `getControlWithCurvature` places it. */
function control(
  pos: Position,
  [x1, y1]: [number, number],
  [x2, y2]: [number, number],
): [number, number] {
  const offset = (d: number) => (d >= 0 ? 0.5 * d : CURVATURE * 25 * Math.sqrt(-d));
  switch (pos) {
    case Position.Left:
      return [x1 - offset(x1 - x2), y1];
    case Position.Right:
      return [x1 + offset(x2 - x1), y1];
    case Position.Top:
      return [x1, y1 - offset(y1 - y2)];
    case Position.Bottom:
      return [x1, y1 + offset(y2 - y1)];
  }
}
