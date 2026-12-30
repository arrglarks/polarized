/**
 * How the tree routes a line: one curve that leaves its source's side
 * straight out and arrives at its target's the same way, as Svelte Flow's
 * `getBezierPath` draws it.
 */
import type { LineRoute, Point } from "./picture";

/** A side of a card. */
export type Side = "left" | "right" | "top" | "bottom";

/** Where a line starts and ends, and the sides of the cards it does so at. */
export interface Ends {
  source: Point;
  sourceSide: Side;
  target: Point;
  targetSide: Side;
}

export function bezier({ source, sourceSide, target, targetSide }: Ends): LineRoute {
  return {
    from: source,
    curves: [
      { c1: control(sourceSide, source, target), c2: control(targetSide, target, source), to: target },
    ],
  };
}

/** How far a line running back bends out before it turns. */
const CURVATURE = 0.25;

/** The control point of a curve's end at `p`, on `side` of its card, towards `q`. */
function control(side: Side, p: Point, q: Point): Point {
  const offset = (d: number) => (d >= 0 ? 0.5 * d : CURVATURE * 25 * Math.sqrt(-d));
  switch (side) {
    case "left":
      return { x: p.x - offset(p.x - q.x), y: p.y };
    case "right":
      return { x: p.x + offset(q.x - p.x), y: p.y };
    case "top":
      return { x: p.x, y: p.y - offset(p.y - q.y) };
    case "bottom":
      return { x: p.x, y: p.y + offset(q.y - p.y) };
  }
}
