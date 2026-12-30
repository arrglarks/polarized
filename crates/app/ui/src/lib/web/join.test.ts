import { describe, expect, test } from "vitest";
import type { Point } from "../picture";
import { link, mapOf } from "./bench/handMade";
import { broken, brokenBy, drawingOf } from "./bench/rules";
import { score } from "./bench/score";
import { web, type Picture, type WebMap } from "./web";

type Links = [number, number][];
type Spots = Record<string, [x: number, y: number]>;

/** A picture of `map` with its cards at `spots`. */
function pictureOf(map: WebMap, spots: Spots): Picture {
  const cards = Object.fromEntries(Object.entries(spots).map(([id, [x, y]]) => [id, { x, y }]));
  expect(Object.keys(cards).sort()).toEqual(Object.keys(web(null, map).cards).sort());
  return { ...web(null, map), cards };
}

/** The picture after `was`, drawn as `before`, has become `map`. Checks the rules, too. */
function updated(was: WebMap, before: Picture, map: WebMap): Picture {
  const after = web(before, map);
  const earlier = new Set([...before.removed.connections, ...was.connections.map((c) => c.id)]);
  expect(brokenBy({ was, previous: before, map, picture: after, earlier })).toEqual([]);
  return after;
}

const faults = (map: WebMap, picture: Picture) => {
  const { crossings, behind } = score(drawingOf(map, picture));
  return crossings + behind;
};
const distance = (p: Point, q: Point) => Math.hypot(p.x - q.x, p.y - q.y);

function expectStill(before: Picture, after: Picture, ids: (number | string)[]): void {
  for (const id of ids) expect(after.cards[id], String(id)).toEqual(before.cards[id]);
}

/** Checks that `ids` have moved in one piece, mirrored left to right (`x` -1), top to bottom (`y` -1) or not at all. */
function expectShape(before: Picture, after: Picture, ids: (number | string)[], x: 1 | -1 = 1, y: 1 | -1 = 1): void {
  const [p, q] = [before.cards[ids[0]], after.cards[ids[0]]];
  expect(q).not.toEqual(p);
  for (const id of ids) {
    const at = before.cards[id];
    expect(after.cards[id], String(id)).toEqual({ x: q.x + x * (at.x - p.x), y: q.y + y * (at.y - p.y) });
  }
}

/** Home 1 with 2 beside it, and far below a chain without a home: 11 to 13 from left to right, and 14 below 12. */
const HOME: Links = [[1, 2]];
const LOOSE: Links = [[11, 12], [12, 13], [12, 14]];
const SPOTS: Spots = { 1: [0, 0], 2: [300, 0], 11: [0, 2000], 12: [300, 2000], 13: [600, 2000], 14: [300, 2200] };
const ids = [1, 2, 11, 12, 13, 14];

describe("a chain without a home that gets connected (D11)", () => {
  const was = mapOf(ids, [...HOME, ...LOOSE], { homes: [1] });
  const joined = mapOf(ids, [...HOME, ...LOOSE, [2, 11]], { homes: [1] });

  test("moves to its new connection in one piece", () => {
    const before = pictureOf(was, SPOTS);
    const after = updated(was, before, joined);
    expectStill(before, after, [1, 2]);
    expectShape(before, after, [11, 12, 13, 14]);
    expect(distance(after.cards[2], after.cards[11])).toBeLessThanOrEqual(331);
    expect(faults(joined, after)).toBe(0);
  });

  test("stays where it is if its line is in no fault and at most 500 px long", () => {
    // From 2 at (300, 0): 300 px across, and 400 px down or one more.
    const at = (y: number): Spots => ({ ...SPOTS, 11: [600, y], 12: [900, y], 13: [1200, y], 14: [900, y + 200] });
    const near = pictureOf(was, at(400));
    expect(updated(was, near, joined).cards).toEqual(near.cards);
    const far = pictureOf(was, at(401));
    expectShape(far, updated(was, far, joined), [11, 12, 13, 14]);
  });

  test("moves although it is near if its line would cross another or pass behind a card", () => {
    const wall = mapOf([...ids, 3, 4], [...HOME, ...LOOSE, [1, 3], [3, 4]], { homes: [1] });
    const map = { ...wall, connections: [...wall.connections, link(2, 11)] };
    const spots: Spots = { ...SPOTS, 11: [300, 400], 12: [600, 400], 13: [900, 400], 14: [600, 600] };
    for (const [three, four] of [[[0, 200], [600, 200]], [[0, 200], [300, 200]]] as [number, number][][]) {
      const before = pictureOf(wall, { ...spots, 3: three, 4: four });
      const after = updated(wall, before, map);
      expectStill(before, after, [1, 2, 3, 4]);
      expectShape(before, after, [11, 12, 13, 14]);
      expect(faults(map, after)).toBe(0);
    }
  });

  test("is mirrored if it fits only so", () => {
    // Beside 2 is a wall of cards, too close for the chain, whose line to 12 would run through it.
    const wall = Array.from({ length: 13 }, (_, i) => 21 + i);
    const links: Links = [...HOME, ...LOOSE, [2, 27], ...wall.slice(1).map((id): [number, number] => [id - 1, id])];
    const walled = mapOf([...ids, ...wall], links, { homes: [2] });
    const at = wall.map((id, i): [number, [number, number]] => [id, [560, 110 * (i - 6)]]);
    const before = pictureOf(walled, { ...SPOTS, 1: [300, -110], ...Object.fromEntries(at) });
    const map = { ...walled, connections: [...walled.connections, link(2, 11)] };
    const after = updated(walled, before, map);
    expectStill(before, after, [1, 2, ...wall]);
    expectShape(before, after, [11, 12, 13, 14], -1);
    expect(faults(map, after)).toBe(0);
  });

  test("is rearranged if it fits neither way, and then nothing else moves", () => {
    // The home has a card in every direction, all near enough for the chain's to run into them.
    const ring: [number, number][] = [[0, -200], [300, -200], [400, 0], [300, 200], [0, 200], [-300, 200], [-400, 0], [-300, -200]];
    const around = ring.map((_, i) => 21 + i);
    // A chain of nine in a square, with the card to connect in the middle.
    const square: [number, number][] = [0, 1, 2, 3, 4, 5, 6, 7, 8].map((i) => [2000 + 250 * (i % 3), 2000 + 120 * Math.floor(i / 3)]);
    const nine = square.map((_, i) => 11 + i);
    const links: Links = [...around.map((id): [number, number] => [1, id]), ...nine.filter((id) => id !== 15).map((id): [number, number] => [15, id])];
    const was = mapOf([1, ...around, ...nine], links, { homes: [1] });
    const before = pictureOf(was, {
      1: [0, 0], ...Object.fromEntries(around.map((id, i) => [id, ring[i]])), ...Object.fromEntries(nine.map((id, i) => [id, square[i]])),
    });
    const map = { ...was, connections: [...was.connections, link(1, 15)] };
    const after = updated(was, before, map);
    expectStill(before, after, [1, ...around]);
    expect(faults(map, after)).toBe(0);
  });

  test("makes other cards way if it is in a fault even so, within the usual limits", () => {
    // Homes 1 and 3 with a line between them that 11 and 12, connected to both sides, have to cross.
    const was = mapOf([1, 2, 3, 4, 11], [[1, 3], [3, 2], [3, 4]], { homes: [1, 3] });
    const before = pictureOf(was, { 1: [0, 0], 3: [900, 0], 2: [450, -200], 4: [450, 200], 11: [0, 1000] });
    const map = { ...was, connections: [...was.connections, link(2, 11), link(4, 11)] };
    const after = updated(was, before, map);
    expectStill(before, after, [1, 3]);
    expect(after.cards[11]).not.toEqual(before.cards[11]);
    expect(faults(map, after)).toBe(0);
  });

  test("goes for single systems, pinned ones among them", () => {
    const systems = [1, 2, 11, 12, 13];
    const was = mapOf(systems, HOME, { homes: [1] });
    const before = pictureOf(was, { 1: [0, 0], 2: [300, 0], 11: [0, 1000], 12: [258, 1000], 13: [516, 1000] });
    const after = updated(was, before, mapOf(systems, [...HOME, [2, 12]], { homes: [1] }));
    // Nothing closes up (D12).
    expectStill(before, after, [1, 2, 11, 13]);
    expect(distance(after.cards[2], after.cards[12])).toBeLessThanOrEqual(331);
  });
});

describe("a chain connected through an unknown system (D11)", () => {
  const unknown = "unknown:2/ABC-123";
  const unknowns = [{ system: 2, sig_id: "ABC-123" }];
  const was = mapOf(ids, [...HOME, ...LOOSE], { homes: [1], unknowns });
  const map = mapOf(ids, [], { homes: [1] });
  map.connections = [...was.connections, link(11, 2, "XYZ-789", "ABC-123")];

  test("puts the system found exactly on its place", () => {
    const before = pictureOf(was, { ...SPOTS, [unknown]: [540, -170] });
    const after = updated(was, before, map);
    expect(after.cards[11]).toEqual({ x: 540, y: -170 });
    expectShape(before, after, [11, 12, 13, 14]);
    expectStill(before, after, [1, 2]);
  });

  test("mirrors the chain for that if need be", () => {
    const before = pictureOf(was, { ...SPOTS, 1: [900, 0], [unknown]: [0, 0] });
    const after = updated(was, before, map);
    expect(after.cards[11]).toEqual({ x: 0, y: 0 });
    expectShape(before, after, [11, 12, 13, 14], -1);
  });

  test("puts it as close as possible if the chain doesn't fit there", () => {
    // Another chain ends where 12 would be, on whichever side, and 14.
    const more: Links = [[31, 32], [32, 33], [33, 34]];
    const walled = { ...was, systems: [...was.systems, ...[31, 32, 33, 34].map((id) => ({ id }))],
      connections: [...was.connections, ...mapOf([], more).connections] };
    const next = { ...map, systems: walled.systems, connections: [...walled.connections, link(11, 2, "XYZ-789", "ABC-123")] };
    const before = pictureOf(walled, {
      ...SPOTS, [unknown]: [300, -200], 31: [700, -400], 32: [700, -200], 33: [-100, -400], 34: [-100, -200],
    });
    const after = updated(walled, before, next);
    expectShape(before, after, [11, 12, 13, 14], after.cards[12].x > after.cards[11].x ? 1 : -1, after.cards[14].y > after.cards[12].y ? 1 : -1);
    expectStill(before, after, [1, 2, 31, 32, 33, 34]);
    const off = distance(after.cards[11], { x: 300, y: -200 });
    expect(off).toBeGreaterThan(0);
    // The rules allow a place 233 px away, found by trying them all. The web wants a little more room.
    expect(off).toBeLessThanOrEqual(300);
    expect(faults(next, after)).toBe(0);
  });
});

describe("several at once (D11)", () => {
  // Home 1 with 2, and three chains without a home of 3, 2 and 1 systems.
  const links: Links = [[1, 2], [21, 22], [22, 23], [31, 32]];
  const systems = [1, 2, 21, 22, 23, 31, 32, 41];
  const spots: Spots = {
    1: [0, 0], 2: [300, 0], 21: [0, 2000], 22: [300, 2000], 23: [300, 2200], 31: [0, 3000], 32: [300, 3000], 41: [0, 4000],
  };

  test("the chain with a home stays, however small it is, and the others move to it one by one", () => {
    const was = mapOf(systems, links, { homes: [1] });
    const before = pictureOf(was, spots);
    // 41 is connected to the rest only through 31.
    const map = mapOf(systems, [...links, [2, 21], [23, 32], [31, 41]], { homes: [1] });
    const after = updated(was, before, map);
    expectStill(before, after, [1, 2]);
    expectShape(before, after, [21, 22, 23]);
    expect(distance(after.cards[23], after.cards[32])).toBeLessThanOrEqual(331);
    expect(distance(after.cards[32], after.cards[31])).toBe(300);
    expect(distance(after.cards[31], after.cards[41])).toBeLessThanOrEqual(331);
    expect(faults(map, after)).toBe(0);
  });

  test("without a home, the one with the most cards stays, unknown systems included", () => {
    const unknowns = [{ system: 31, sig_id: "ABC-123" }, { system: 31, sig_id: "DEF-456" }];
    const was = mapOf(systems, links, { unknowns });
    const before = pictureOf(was, { ...spots, "unknown:31/ABC-123": [-300, 3000], "unknown:31/DEF-456": [0, 3200] });
    const map = mapOf(systems, [...links, [2, 21], [23, 32], [31, 41]], { unknowns });
    const after = updated(was, before, map);
    expectStill(before, after, [31, 32, "unknown:31/ABC-123", "unknown:31/DEF-456"]);
    expectShape(before, after, [21, 22, 23]);
    for (const [a, b] of [[23, 32], [2, 21], [31, 41], [1, 2]]) {
      expect(distance(after.cards[a], after.cards[b]), `${a}-${b}`).toBeLessThanOrEqual(331);
    }
    expect(faults(map, after)).toBe(0);
  });

  test("chains with a home stay where they are, and one without goes to the one it is connected to", () => {
    const was = mapOf(systems, links, { homes: [1, 22] });
    const before = pictureOf(was, spots);
    const map = mapOf(systems, [...links, [2, 21], [1, 32]], { homes: [1, 22] });
    const after = updated(was, before, map);
    expectStill(before, after, [1, 2, 21, 22, 23]);
    expect(distance(after.cards[1], after.cards[32])).toBeLessThanOrEqual(331);
  });

  test("a chain connected through a system that is new, too, goes to that one", () => {
    const was = mapOf(systems, links, { homes: [1] });
    const before = pictureOf(was, spots);
    const map = mapOf([...systems, 5, 6], [...links, [2, 5], [5, 6], [6, 21]], { homes: [1] });
    const after = updated(was, before, map);
    expectStill(before, after, [1, 2, 31, 32, 41]);
    expectShape(before, after, [21, 22, 23]);
    for (const [a, b] of [[2, 5], [5, 6], [6, 21]]) expect(distance(after.cards[a], after.cards[b])).toBeLessThanOrEqual(331);
    expect(faults(map, after)).toBe(0);
  });
});

describe("two chains without a home (D11)", () => {
  test("the one with fewer cards moves", () => {
    const links: Links = [[1, 2], [11, 12], [12, 13]];
    const was = mapOf([1, 2, 11, 12, 13], links);
    const before = pictureOf(was, { 1: [0, 0], 2: [300, 0], 11: [0, 2000], 12: [300, 2000], 13: [600, 2000] });
    const after = updated(was, before, mapOf([1, 2, 11, 12, 13], [...links, [1, 13]]));
    expectStill(before, after, [11, 12, 13]);
    expect(distance(after.cards[1], after.cards[13])).toBeLessThanOrEqual(331);
    expectShape(before, after, [1, 2]);
  });

  test("on a tie, the one with the lowest system ID stays", () => {
    // 9 and 100: by number, not as text. The one below is listed first.
    for (const low of [9, 101]) {
      const links: Links = [[100, 102], [low, 103]];
      const was = mapOf([102, 103, 100, low], links);
      const before = pictureOf(was, { 100: [0, 0], 102: [300, 0], [low]: [0, 2000], 103: [300, 2000] });
      const after = updated(was, before, mapOf([102, 103, 100, low], [...links, [102, 103]]));
      expectStill(before, after, low === 9 ? [9, 103] : [100, 102]);
      expectShape(before, after, low === 9 ? [100, 102] : [101, 103]);
    }
  });

  test("the unknown system the connection replaces still counts for its chain", () => {
    const unknowns = [{ system: 13, sig_id: "ABC-123" }];
    const links: Links = [[1, 2], [12, 13]];
    const was = mapOf([1, 2, 12, 13], links, { unknowns });
    const before = pictureOf(was, { 1: [0, 0], 2: [300, 0], 12: [0, 2000], 13: [300, 2000], "unknown:13/ABC-123": [600, 2000] });
    const map = { ...mapOf([1, 2, 12, 13], links), connections: [...was.connections, link(1, 13, null, "ABC-123")] };
    const after = updated(was, before, map);
    expectStill(before, after, [12, 13]);
    expect(after.cards[1]).toEqual({ x: 600, y: 2000 });
  });
});

describe("an undone removal that connects chains (D6, D11)", () => {
  // Home 1, and a pinned system 4 that stays when what leads to it is removed.
  const links: Links = [[1, 2], [2, 3], [3, 4]];
  const whole = mapOf([1, 2, 3, 4], links, { homes: [1] });
  const before = () => pictureOf(whole, { 1: [0, 0], 2: [300, 0], 3: [900, 0], 4: [1800, 0] });

  test("puts its systems back where they were and moves nothing, however long the lines", () => {
    const cut = mapOf([1, 4], [], { homes: [1] });
    const was = before();
    const without = updated(whole, was, cut);
    expectStill(was, without, [1, 4]);
    const back = web(without, whole);
    expect(back.cards).toEqual(was.cards);
  });

  test("does so for a connection between systems that stayed, too", () => {
    const cut = mapOf([1, 2, 3, 4], links.slice(0, 2), { homes: [1] });
    const was = before();
    expect(web(updated(whole, was, cut), whole).cards).toEqual(was.cards);
  });

  test("moves nothing even if a system's place has been taken", () => {
    const cut = mapOf([1, 4], [], { homes: [1] });
    const without = web(before(), cut);
    const other = mapOf([1, 4, 8, 9], [[8, 9]], { homes: [1] });
    const taken: Picture = { ...web(without, other), cards: { ...without.cards, 8: { x: 900, y: 0 }, 9: { x: 900, y: 300 } } };
    const map = mapOf([1, 2, 3, 4, 8, 9], [...links, [8, 9]], { homes: [1] });
    const back = web(taken, map);
    expectStill(taken, back, [1, 4, 8, 9]);
    expect(back.cards[2]).toEqual({ x: 300, y: 0 });
    expect(back.cards[3]).not.toEqual({ x: 900, y: 0 });
  });

  test("but the same chain connected by another connection moves", () => {
    const cut = mapOf([1, 2, 4], links.slice(0, 1), { homes: [1] });
    const was = before();
    const without = web(was, cut);
    const after = web(without, mapOf([1, 2, 4], [[1, 2], [2, 4]], { homes: [1] }));
    expectStill(was, after, [1, 2]);
    expect(distance(after.cards[2], after.cards[4])).toBeLessThanOrEqual(331);
  });
});

describe("a connection added again after it was removed (D6, D11)", () => {
  /** The same pair of systems has the same connection ID, but a new hole is first seen at another time (ADR 0010, 0011). */
  const joinedAt = (first_seen: number) =>
    mapOf(ids, [], { homes: [1], connections: [...HOME, ...LOOSE].map(([a, b]) => link(a, b)).concat({ ...link(2, 11), first_seen }) });
  const cut = mapOf(ids, [...HOME, ...LOOSE], { homes: [1] });
  const before = pictureOf(joinedAt(1000), SPOTS);
  const apart = web(before, cut);

  test("is a new line, which its chain moves to", () => {
    const after = web(apart, joinedAt(2000));
    expectStill(before, after, [1, 2]);
    expectShape(before, after, [11, 12, 13, 14]);
    expect(distance(after.cards[2], after.cards[11])).toBeLessThanOrEqual(331);
  });

  test("isn't one if an undo brings it back, also after a restart that forgot when it was first seen", () => {
    expect(web(apart, joinedAt(1000)).cards).toEqual(before.cards);
    const saved: Picture = { ...before, connections: before.connections.map(({ id, a, b }) => ({ id, a, b })) };
    expect(web(web(saved, cut), joinedAt(1000)).cards).toEqual(before.cards);
  });

  test("doesn't bring a system that went with it back to its old place", () => {
    const mapAt = (first_seen: number) =>
      mapOf([1, 2, 3], [], { homes: [1], connections: [link(1, 2), { ...link(2, 3), first_seen }] });
    const drawn = pictureOf(mapAt(1000), { 1: [0, 0], 2: [300, 0], 3: [300, 2000] });
    const without = web(drawn, mapOf([1, 2], [[1, 2]], { homes: [1] }));
    expect(web(without, mapAt(1000)).cards).toEqual(drawn.cards);
    const again = web(without, mapAt(2000));
    expect(distance(again.cards[2], again.cards[3])).toBeLessThan(500);
  });
});
