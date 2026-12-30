import { expect, test } from "vitest";
import type { ConnectionLine } from "./bindings";
import { flowGraph, withOutline, withRoute, type DrawnMap, type MapEdge } from "./flow";
import type { LineRoute, Picture, Point } from "./picture";
import { svgPath } from "./picture";
import { WebLines } from "./webLines.svelte";

const straight = (from: Point, to: Point): LineRoute => ({ from, curves: [{ c1: from, c2: to, to }] });
const across = straight({ x: 0, y: 100 }, { x: 200, y: 100 });
const down = straight({ x: 100, y: 0 }, { x: 100, y: 200 });

/** Two lines that cross: connections `1:2`, across, and `3:4`, down. */
function edges({ mass = null }: { mass?: "Critical" | null } = {}): MapEdge[] {
  const connection = (id: string, a: number, b: number) =>
    ({ id, a, b, collapsed: false, eve_scout_entry: null, reported: { eol: null, mass: mass && { mass, at: 0 }, collapsed: null } }) as ConnectionLine;
  const map = { homes: [], systems: [], connections: [connection("1:2", 1, 2), connection("3:4", 3, 4)], unknowns: [], groups: [] } as DrawnMap;
  const line = (id: string, source: string, target: string, route: LineRoute) => ({ id, source, target, route, label: null, dashed: false });
  const picture: Picture = { cards: {}, lines: [line("1:2", "1", "2", across), line("3:4", "3", "4", down)] };
  return flowGraph(map, picture).edges;
}

/** Which of the two lines has a gap, and how wide it is, in px. */
function gapOf(shown: MapEdge[]): [string, number][] {
  const lines = new WebLines({ shown: () => true, edges: () => shown });
  return shown.flatMap((e) => {
    const path = lines.path(e.id, e.data!.route);
    if (path === svgPath(e.data!.route)) return [];
    const [, before, after] = path.match(/^M\S+ C\S+ \S+ (\S+) M(\S+) C/)!;
    const [p, q] = [before, after].map((at) => at.split(",").map(Number));
    return [[e.id, Math.round(Math.hypot(p[0] - q[0], p[1] - q[1]))] as [string, number]];
  });
}

const routeOver = (id: string) => ({ cards: new Set<string>(), lines: new Map([[id, "2"]]), exits: new Map(), pointed: null });

test("the gap follows the picked route and the outlined row, with the picture as it was (#688 D20)", () => {
  const plain = edges();
  // 2 px of the line on top and 5 px free on both sides.
  expect(gapOf(plain)).toEqual([["1:2", 12]]);
  expect(gapOf(withRoute([], plain, routeOver("1:2")).edges)).toEqual([["3:4", 15]]);
  expect(gapOf(withOutline([], plain, { connection: "1:2", system: 2 }).edges)).toEqual([["3:4", 14]]);
  expect(gapOf(edges({ mass: "Critical" }))).toEqual([["1:2", 14]]);
});

test("the tree's lines have no gaps", () => {
  const lines = new WebLines({ shown: () => false, edges });
  expect(lines.path("1:2", across)).toBe(svgPath(across));
});
