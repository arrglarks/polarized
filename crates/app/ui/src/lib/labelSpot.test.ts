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

describe("labelSpot", () => {
  test("with no far end the label sits at the line's middle, centred, as Svelte Flow puts it", () => {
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

  test("on a line shorter than two gaps it stops at the middle", () => {
    const short = { ...straight, targetX: LABEL_GAP };
    expect(labelSpot(short, "target").x).toBeCloseTo(LABEL_GAP / 2, 0);
  });
});
