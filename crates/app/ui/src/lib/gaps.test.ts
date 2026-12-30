import { describe, expect, test } from "vitest";
import { gapsIn, type LineLook } from "./gaps";
import type { LineRoute, Point } from "./picture";

const PLAIN: LineLook = { type: "connection", highlighted: false, imported: false, collapsed: false, width: 2 };

interface Line {
  id: string;
  source: string;
  target: string;
  route: LineRoute;
}

/** A line through `points`, straight between them, each piece a curve of its own. */
function line(id: string, ...points: [number, number][]): Line {
  const at = points.map(([x, y]) => ({ x, y }));
  const curves = at.slice(1).map((to, i) => {
    const on = (t: number) => ({ x: at[i].x + (to.x - at[i].x) * t, y: at[i].y + (to.y - at[i].y) * t });
    return { c1: on(1 / 3), c2: on(2 / 3), to };
  });
  return { id, source: `${id}1`, target: `${id}2`, route: { from: at[0], curves } };
}

/** The parts of each line with a gap that are drawn, from end to end. */
function drawn(lines: Line[], looks: Record<string, Partial<LineLook>> = {}): Record<string, [Point, Point][]> {
  const gaps = gapsIn(lines, (id) => ({ ...PLAIN, ...looks[id] }));
  return Object.fromEntries([...gaps].map(([id, parts]) =>
    [id, parts.map(({ from, curves }): [Point, Point] => [from, curves.at(-1)!.to])]));
}

const across = line("a", [0, 0], [200, 0]);
const down = line("b", [100, -100], [100, 100]);

describe("gaps where lines cross (D20)", () => {
  test("the less important line has one, 5 px clear of the other on both sides", () => {
    const { a, ...rest } = drawn([across, down]);
    expect(rest).toEqual({});
    expect(a).toHaveLength(2);
    expect(a[0][0]).toEqual({ x: 0, y: 0 });
    expect(a[0][1].x).toBeCloseTo(94, 1);
    expect(a[1][0].x).toBeCloseTo(106, 1);
    expect(a[1][1]).toEqual({ x: 200, y: 0 });
  });

  test("lines that don't cross have none", () => {
    expect(drawn([across, line("b", [100, 10], [100, 100]), line("c", [0, 20], [90, 20])])).toEqual({});
  });

  // From most to least important.
  const order: [string, Partial<LineLook>][] = [
    ["on the picked route or outlined", { highlighted: true }],
    ["another connection", {}],
    ["to an unknown system", { type: "unknown" }],
    ["imported", { imported: true }],
    ["collapsed", { collapsed: true }],
  ];
  const pairs = order.flatMap(([more, over], i) => order.slice(i + 1).map(([less, under]) => ({ more, over, less, under })));

  test.each(pairs)("of one $more and one $less, the latter has it", ({ over, under }) => {
    // Whichever comes first, in the list or by its ID.
    for (const lines of [[across, down], [down, across]]) {
      expect(Object.keys(drawn(lines, { a: over, b: under }))).toEqual(["b"]);
      expect(Object.keys(drawn(lines, { a: under, b: over }))).toEqual(["a"]);
    }
  });

  test("a line to folded dead ends counts as an imported one", () => {
    const folded: Partial<LineLook> = { type: "deadEnds" };
    expect(Object.keys(drawn([across, down], { a: { type: "unknown" }, b: folded }))).toEqual(["b"]);
    expect(Object.keys(drawn([across, down], { a: { collapsed: true }, b: folded }))).toEqual(["a"]);
    // Equally important: as between any two such lines.
    for (const other of [folded, { imported: true }]) {
      expect(Object.keys(drawn([across, down], { a: other, b: folded }))).toEqual(["a"]);
      expect(Object.keys(drawn([across, down], { a: folded, b: other }))).toEqual(["a"]);
    }
  });

  test("on the picked route or outlined, a line has none whatever else it is", () => {
    for (const else_ of [{ collapsed: true }, { imported: true }, { type: "deadEnds" }] as Partial<LineLook>[]) {
      expect(Object.keys(drawn([across, down], { a: { ...else_, highlighted: true } }))).toEqual(["b"]);
    }
    // One that is imported and collapsed counts as collapsed.
    expect(Object.keys(drawn([across, down], { a: { imported: true }, b: { imported: true, collapsed: true } }))).toEqual(["b"]);
  });

  test("of two equally important ones it is always the same, whatever order they come in", () => {
    expect(drawn([down, across])).toEqual(drawn([across, down]));
  });

  test("two lines of the same card have none where they cross", () => {
    for (const shared of [{ source: "a1" }, { target: "a1" }, { source: "a2" }, { target: "a2" }]) {
      expect(drawn([across, { ...down, ...shared }])).toEqual({});
    }
  });

  test("a wider line, or one that crosses at a slant, takes a wider gap", () => {
    const size = ([before, after]: [Point, Point][]) => after[0].x - before[1].x;
    expect(size(drawn([across, down], { b: { highlighted: true, width: 5 } }).a)).toBeCloseTo(15, 1);
    const slanted = line("b", [0, -100], [200, 100]);
    expect(size(drawn([across, slanted]).a)).toBeCloseTo(12 * Math.SQRT2, 1);
    const flat = line("b", [0, -5], [200, 5]);
    expect(size(drawn([across, flat]).a)).toBeLessThanOrEqual(44.1);
  });

  test("a line has a gap at each crossing, and one for two that are close together", () => {
    const others = [line("b", [50, -10], [50, 10]), line("c", [150, -10], [150, 10]), line("d", [158, -10], [158, 10])];
    const { a } = drawn([across, ...others]);
    expect(a.map(([p, q]) => [Math.round(p.x), Math.round(q.x)])).toEqual([[0, 44], [56, 144], [164, 200]]);
  });

  test("a gap at the end of a line leaves no crumb", () => {
    const { a } = drawn([across, line("b", [8, -10], [8, 10])]);
    expect(a.map(([p, q]) => [Math.round(p.x), Math.round(q.x)])).toEqual([[14, 200]]);
  });

  test("the parts lie on the line, also where it bends and has several curves", () => {
    const bent: Line = {
      ...across,
      route: {
        from: { x: 0, y: 0 },
        curves: [
          { c1: { x: 0, y: 60 }, c2: { x: 40, y: 100 }, to: { x: 100, y: 100 } },
          { c1: { x: 160, y: 100 }, c2: { x: 200, y: 60 }, to: { x: 200, y: 0 } },
        ],
      },
    };
    const parts = gapsIn([bent, line("b", [80, 0], [80, 200])], () => PLAIN).get("a")!;
    expect(parts.map((p) => p.curves.length)).toEqual([1, 2]);
    expect(parts[1].curves[1]).toEqual(bent.route.curves[1]);
    const [before, after] = [parts[0].curves[0].to, parts[1].from];
    expect(Math.hypot(before.x - 80, before.y - 98)).toBeCloseTo(6, 0);
    expect(Math.hypot(after.x - 80, after.y - 98)).toBeCloseTo(6, 0);
  });
});
