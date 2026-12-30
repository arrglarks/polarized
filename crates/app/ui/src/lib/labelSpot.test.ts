import { Position, getBezierPath } from "@xyflow/svelte";
import { describe, expect, test } from "vitest";
import { bezier, type Ends } from "./bezier";
import { LABEL_GAP, labelSpot } from "./labelSpot";
import { svgPath } from "./picture";

// A line from a card's right side to the next card's left, as on the map.
const straight: Ends = {
  source: { x: 0, y: 0 },
  sourceSide: "right",
  target: { x: 300, y: 0 },
  targetSide: "left",
};
const curved = { ...straight, target: { x: 300, y: 200 } };
const back = { ...straight, target: { x: -300, y: 200 } };

/** What Svelte Flow draws for `ends`: the path, and the spot in its middle. */
function drawnBySvelteFlow({ source, sourceSide, target, targetSide }: Ends) {
  const [path, x, y] = getBezierPath({
    sourceX: source.x,
    sourceY: source.y,
    sourcePosition: sourceSide as Position,
    targetX: target.x,
    targetY: target.y,
    targetPosition: targetSide as Position,
  });
  return { path, x, y };
}

/** How far `p` is from the path Svelte Flow draws for `ends`. */
function offPath(ends: Ends, p: { x: number; y: number }): number {
  const { path } = drawnBySvelteFlow(ends);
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

describe("bezier", () => {
  test("draws the line Svelte Flow draws, whichever way it runs", () => {
    const down: Ends = { ...curved, sourceSide: "bottom", targetSide: "top" };
    const up: Ends = { ...down, target: { x: 50, y: -100 } };
    for (const ends of [straight, curved, back, down, up]) {
      expect(svgPath(bezier(ends))).toBe(drawnBySvelteFlow(ends).path);
    }
  });
});

describe("labelSpot", () => {
  test("with no label end the label sits at the line's middle, centred, as Svelte Flow puts it", () => {
    const { x, y } = drawnBySvelteFlow(curved);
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
    for (const ends of [curved, back]) {
      for (const end of ["source", "target"] as const) {
        expect(offPath(ends, labelSpot(ends, end))).toBeLessThan(0.5);
      }
    }
  });

  test("on a line shorter than two gaps it stops at the middle, on Svelte Flow's curve", () => {
    const short = { ...curved, target: { x: LABEL_GAP, y: LABEL_GAP / 2 } };
    const { x, y } = drawnBySvelteFlow(short);
    const spot = labelSpot(short, "target");
    expect(spot.x).toBeCloseTo(x, 1);
    expect(spot.y).toBeCloseTo(y, 1);
  });
});
