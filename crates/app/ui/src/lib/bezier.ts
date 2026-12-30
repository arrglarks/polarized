/**
 * How the tree routes a line: one curve that leaves its source's side
 * straight out and arrives at its target's the same way, as Svelte Flow's
 * `getBezierPath` draws it. Between the same side of two cards next to each
 * other it is an arc (#714).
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
  /** How far `source` and `target` are moved along their sides, down or to the
   * right, to draw the line beside another between the same cards. */
  aside?: number;
  /** Makes the line an arc beside its two cards, between their right sides or
   * their bottoms: how far out from `source` and `target` its middle is. */
  out?: number;
}

export function bezier({ source, sourceSide, target, targetSide, aside = 0, out }: Ends): LineRoute {
  if (out !== undefined) {
    // The control points count for 3/4 of the middle.
    const beyond = (p: Point) =>
      sourceSide === "right" ? { x: p.x + out / 0.75, y: p.y } : { x: p.x, y: p.y + out / 0.75 };
    return { from: source, curves: [{ c1: beyond(source), c2: beyond(target), to: target }] };
  }
  const c1 = control(sourceSide, source, target);
  const c2 = control(targetSide, target, source);
  if (aside !== 0) {
    const across = sourceSide === "left" || sourceSide === "right";
    const bend = bendAside(source, c1, c2, target, across, aside);
    for (const c of [c1, c2]) c[across ? "x" : "y"] += bend;
  }
  return { from: source, curves: [{ c1, c2, to: target }] };
}

/**
 * How far the control points of a line moved `aside` go along with it, across
 * the map or else down it. Without that, two lines side by side at their cards
 * would nearly touch where they run steeply. With it the middle of the line
 * is `aside` away from where it was, at a right angle to the line.
 */
function bendAside(from: Point, c1: Point, c2: Point, to: Point, across: boolean, aside: number): number {
  // Which way the line runs in its middle, where the control points count
  // for 3/4 of the place.
  const x = to.x - from.x + c2.x - c1.x;
  const y = to.y - from.y + c2.y - c1.y;
  const [along, sideways] = across ? [x, y] : [y, x];
  return (-aside * sideways) / (Math.hypot(along, sideways) + along) / 0.75;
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
