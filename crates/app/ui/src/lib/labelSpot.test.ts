import { Position, getBezierPath } from "@xyflow/svelte";
import { describe, expect, test } from "vitest";
import { LABEL_GAP, labelSpot } from "./labelSpot";

// A line from a card's right side to the next card's left, as on the map.
const straight = {
  sourceX: 0,
  sourceY: 0,
  sourcePosition: Position.Right,
  targetX: 300,
  targetY: 0,
  targetPosition: Position.Left,
};
const curved = { ...straight, targetY: 200 };

/** How far `p` is from the path Svelte Flow draws for `ends`. */
function offPath(ends: typeof straight, p: { x: number; y: number }): number {
  const [path] = getBezierPath(ends);
  const [x0, y0, x1, y1, x2, y2, x3, y3] = path.match(/-?[\d.]+/g)!.map(Number);
  let nearest = Infinity;
  for (let i = 0; i <= 10000; i++) {
    const t = i / 10000;
    const u = 1 - t;
    const x = u * u * u * x0 + 3 * u * u * t * x1 + 3 * u * t * t * x2 + t * t * t * x3;
    const y = u * u * u * y0 + 3 * u * u * t * y1 + 3 * u * t * t * y2 + t * t * t * y3;
    nearest = Math.min(nearest, Math.hypot(x - p.x, y - p.y));
  }
  return nearest;
}

describe("labelSpot", () => {
  test("with no label end the label sits at the line's middle, centred, as Svelte Flow puts it", () => {
    const [, x, y] = getBezierPath(curved);
    expect(labelSpot(curved, null)).toEqual({ x, y, shift: [0, 0] });
  });

  test("at the target end it sits just short of the target card and reaches back along the line", () => {
    expect(labelSpot(straight, "target")).toEqual({
      x: expect.closeTo(300 - LABEL_GAP, 1),
      y: expect.closeTo(0, 6),
      shift: [-50, 0],
    });
  });

  test("at the source end it sits just past the source card and reaches out along the line", () => {
    expect(labelSpot(straight, "source")).toEqual({
      x: expect.closeTo(LABEL_GAP, 1),
      y: expect.closeTo(0, 6),
      shift: [50, 0],
    });
  });

  test("on a curved line it keeps to the line, level with the card it leads to", () => {
    const spot = labelSpot(curved, "target");
    expect(spot.x).toBeCloseTo(300 - LABEL_GAP, 0);
    expect(Math.abs(spot.y - 200)).toBeLessThan(2);
  });

  test("it is on the path Svelte Flow draws, a line running back included", () => {
    const back = { ...curved, targetX: -300 };
    for (const ends of [curved, back]) {
      for (const end of ["source", "target"] as const) {
        expect(offPath(ends, labelSpot(ends, end))).toBeLessThan(0.5);
      }
    }
  });

  test("on a line shorter than two gaps it stops at the middle, on Svelte Flow's curve", () => {
    const short = { ...curved, targetX: LABEL_GAP, targetY: LABEL_GAP / 2 };
    const [, x, y] = getBezierPath(short);
    const spot = labelSpot(short, "target");
    expect(spot.x).toBeCloseTo(x, 1);
    expect(spot.y).toBeCloseTo(y, 1);
  });
});
