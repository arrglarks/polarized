import { describe, expect, test } from "vitest";
import { CARD, type PictureLine, type Point } from "../picture";
import { link, mapOf } from "./bench/handMade";
import { flattened } from "./bench/rules";
import { score } from "./bench/score";
import { web, type WebMap } from "./web";

type Places = Record<string, [x: number, y: number]>;

/** The lines of `map` with its cards at `places`, by ID. The cards stay there, as nothing is new. */
function linesOf(map: WebMap, places: Places): Map<string, PictureLine> {
  const cards = Object.fromEntries(Object.entries(places).map(([id, [x, y]]) => [id, { x, y }]));
  const picture = web({ ...web(null, map), cards }, map);
  expect(picture.cards).toEqual(cards);
  return new Map(picture.lines.map((l) => [l.id, l]));
}

/** How far `p` is outside the card at a corner; 0 on its edge or within it. */
function outside(p: Point, [x, y]: Places[string]): number {
  return Math.hypot(
    Math.max(0, x - p.x, p.x - x - CARD.width),
    Math.max(0, y - p.y, p.y - y - CARD.height),
  );
}

/** How near `points` come to one of the cards at `corners`. */
function nearest(points: Point[], corners: Places[string][]): number {
  return Math.min(...points.flatMap((p) => corners.map((c) => outside(p, c))));
}

function lengthOf(points: Point[]): number {
  return points.slice(1).reduce((sum, p, i) => sum + Math.hypot(p.x - points[i].x, p.y - points[i].y), 0);
}

/** The point halfway along a line. */
function halfway(points: Point[]): Point {
  const half = lengthOf(points) / 2;
  return points.find((_, i) => lengthOf(points.slice(0, i + 1)) >= half)!;
}

describe("lines (D18)", () => {
  test("a line runs from the edge of one card to that of the other", () => {
    const places: Places = { 1: [0, 0], 2: [500, 300] };
    const line = linesOf(mapOf([1, 2], [[2, 1]]), places).get("2-1")!;
    expect(line).toMatchObject({ source: "1", target: "2", dashed: false });
    const points = flattened(line.route);
    expect(outside(points[0], places[1])).toBeCloseTo(1, 0);
    expect(outside(points.at(-1)!, places[2])).toBeCloseTo(1, 0);
    for (const p of points) expect(Math.min(outside(p, places[1]), outside(p, places[2]))).toBeGreaterThan(0.5);
  });

  test("a chain runs through a system in one sweep", () => {
    // From 2, 1 lies to the left and 3 below on the right: 124° apart.
    // The curves turn as they go, so at the card's edge they aren't quite opposite.
    const lines = linesOf(mapOf([1, 2, 3], [[1, 2], [2, 3]]), { 1: [0, 0], 2: [500, 0], 3: [700, 300] });
    const [to, from] = [flattened(lines.get("1-2")!.route).reverse(), flattened(lines.get("2-3")!.route)];
    const angle = ([p, , , q]: Point[]) => Math.atan2(q.y - p.y, q.x - p.x);
    const between = Math.abs(angle(to) - angle(from)) * (180 / Math.PI);
    expect(Math.min(between, 360 - between)).toBeGreaterThan(150);
  });

  test("a line bends past a card between its own", () => {
    const places: Places = { 1: [0, 0], 2: [800, 0], 3: [400, 10] };
    const { route } = linesOf(mapOf([1, 2, 3], [[1, 2]]), places).get("1-2")!;
    expect(nearest(flattened(route), [places[3]])).toBeGreaterThan(5);
    expect(route.curves).toHaveLength(1);
  });

  test("two lines of one card that would bend onto each other don't", () => {
    // From a random map: 1 to 2 and to 3 leave to the same side, a bit apart.
    const places: Places = {
      1: [-250, 916], 2: [671, 573], 3: [183, 676], 4: [782, 354], 5: [1303, 900], 6: [101, 559], 7: [562, 447], 8: [637, 845],
      9: [255, 805], 10: [-483, 760], 11: [332, 528], 12: [-475, -23], 13: [1161, 716], 14: [-135, 754],
    };
    const lines = linesOf(mapOf(Object.keys(places).map(Number), [
      [2, 4], [1, 5], [3, 6], [2, 7], [1, 8], [2, 8], [1, 9], [1, 10], [1, 2], [1, 3], [1, 12], [2, 11], [2, 3], [2, 13], [3, 11], [1, 14],
    ]), places);
    const drawn = [...lines.values()].map(({ id, source, target, route }) => ({ id, source, target, points: flattened(route) }));
    const cards = Object.entries(places).map(([id, [x, y]]) => ({ id, x, y, ...CARD }));
    expect(score({ cards, lines: drawn, labels: [], signatures: [] }).hidden).toBe(0);
  });

  /** Eleven cards one on the other, higher than any curve bends, between 1 and 2. */
  const wall: Places = Object.fromEntries(Array.from({ length: 11 }, (_, i) => [i + 3, [500, 64 * (i - 6)]]));
  const walled = [1, 2, ...Object.keys(wall).map(Number)];

  test("a line that no curve gets past the cards is led around their corners", () => {
    const { route } = linesOf(mapOf(walled, [[1, 2]]), { 1: [0, 0], 2: [1000, 0], ...wall }).get("1-2")!;
    const points = flattened(route);
    expect(nearest(points, Object.values(wall))).toBeGreaterThan(5);
    // The lower end is nearer: 320 px below, and the way there is short.
    expect(Math.max(...points.map((p) => p.y))).toBeLessThan(320 + 30);
    expect(lengthOf(points)).toBeLessThan(1150);
    // Smooth: no two pieces meet at more than 20°.
    points.slice(2).forEach((p, i) => {
      const [a, b] = [points[i], points[i + 1]];
      const [ux, uy, vx, vy] = [b.x - a.x, b.y - a.y, p.x - b.x, p.y - b.y];
      expect(ux * vx + uy * vy).toBeGreaterThanOrEqual(0.94 * Math.hypot(ux, uy) * Math.hypot(vx, vy));
    });
  });

  test("lines to unknown systems and to folded dead ends pass no card either", () => {
    const map = mapOf([1, 2, 3, 4, 5], [[1, 2], [2, 5]], {
      unknowns: [{ system: 1, sig_id: "ABC-123" }],
      dead_ends: [{ hub: 2, systems: [5] }],
    });
    const places: Places = {
      1: [0, 0], 2: [0, 300], 3: [400, 0], 4: [400, 300], "unknown:1/ABC-123": [800, 0], "group:2": [800, 300],
    };
    const lines = linesOf(map, places);
    expect([...lines.keys()].sort()).toEqual(["1-2", "group:2", "unknown:1/ABC-123"]);
    expect(lines.get("group:2")).toMatchObject({ source: "2", target: "group:2" });
    expect(lines.get("unknown:1/ABC-123")).toMatchObject({ source: "1", target: "unknown:1/ABC-123" });
    for (const id of ["group:2", "unknown:1/ABC-123"]) {
      expect(nearest(flattened(lines.get(id)!.route), [places[3], places[4]]), id).toBeGreaterThan(5);
    }
  });

  test("lines follow from the picture alone, not from which system is a home", () => {
    const links: [number, number][] = [[1, 2], [2, 3], [3, 4], [4, 1], [5, 6]];
    const places: Places = { 1: [0, 0], 2: [400, 60], 3: [500, 350], 4: [30, 300], 5: [900, 0], 6: [900, 200] };
    const at = (homes: number[]) => linesOf(mapOf([1, 2, 3, 4, 5, 6], links, { homes }), places);
    expect(at([5, 3])).toEqual(at([]));
  });

  describe("connections between the same two systems (D19)", () => {
    const parallel = (ids: string[], more: number[] = []) =>
      ({ ...mapOf([1, 2, ...more]), connections: ids.map((id) => ({ ...link(1, 2), id })) });
    /** The middle of each line of `map`, in the order of `ids`. */
    const middles = (map: WebMap, places: Places, ids: string[]) => {
      const lines = linesOf(map, places);
      return ids.map((id) => halfway(flattened(lines.get(id)!.route)));
    };

    test.each([
      ["side by side", [600, 0]],
      ["one above the other", [0, 400]],
      ["at an angle", [450, 330]],
    ] as [string, Places[string]][])("get curves about 43 px apart in the middle, in the order of their IDs, %s", (_, second) => {
      const places: Places = { 1: [0, 0], 2: second };
      const size = Math.hypot(...second);
      for (const ids of [["a", "b"], ["a", "b", "c"]]) {
        // From 1 to 2, the first is always on the left.
        const map = parallel([...ids].reverse());
        const spots = middles(map, places, ids).map((p) => (p.y * second[0] - p.x * second[1]) / size);
        spots.slice(1).forEach((s, i) => expect(s - spots[i]).toBeCloseTo(43, -1));
        // Whichever end each is stored from.
        const turned = { ...map, connections: map.connections.map((c, i) => (i === 0 ? { ...c, a: 2, b: 1 } : c)) };
        expect(linesOf(turned, places)).toEqual(linesOf(map, places));
      }
    });

    test("bend past a card together, and are led around corners side by side", () => {
      const ids = ["a", "b"];
      const [p, q] = middles(parallel(ids, [3]), { 1: [0, 0], 2: [800, 0], 3: [400, 10] }, ids);
      expect(Math.hypot(p.x - q.x, p.y - q.y)).toBeCloseTo(43, -1);
      const lines = linesOf(parallel(ids, walled.slice(2)), { 1: [0, 0], 2: [1000, 0], ...wall });
      const [a, b] = ids.map((id) => flattened(lines.get(id)!.route));
      expect(nearest([...a, ...b], Object.values(wall))).toBeGreaterThan(5);
      // Below the wall, the first is the inner one, as it is on the left.
      expect(halfway(b).y - halfway(a).y).toBeCloseTo(43, -1);
    });

    test("stay side by side through a gap that is too narrow for their curves", () => {
      // The wall with a gap of 40 px at the height of the line between 1 and 2.
      const gap = Object.fromEntries(Object.entries(wall).map(([id, [x, y]]) => [id, [x, y < 0 ? y + 12 : y + 52]])) as Places;
      const places: Places = { 1: [0, 0], 2: [1000, 0], ...gap };
      const lines = linesOf(parallel(["a", "b"], walled.slice(2)), places);
      const [a, b] = ["a", "b"].map((id) => flattened(lines.get(id)!.route));
      expect(nearest([...a, ...b], Object.values(gap))).toBeGreaterThan(5);
      expect(halfway(b).y - halfway(a).y).toBeCloseTo(20, -1);
    });
  });
});
