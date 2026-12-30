import { describe, expect, test } from "vitest";
import { CARD, type LabelSpot, type Point } from "../picture";
import { link, mapOf } from "./bench/handMade";
import { flattened } from "./bench/rules";
import { distanceTo } from "./bench/score";
import { web, type Picture, type WebMap } from "./web";

type Places = Record<string, [x: number, y: number]>;
type Widths = Record<string, number>;

/** `map` with its cards at `places`, drawn afresh. The cards stay there, as nothing is new. */
function pictureOf(map: WebMap, places: Places, labelWidths: Widths): Picture {
  const cards = Object.fromEntries(Object.entries(places).map(([id, [x, y]]) => [id, { x, y }]));
  const picture = web({ ...web(null, map), cards, lines: [] }, map, { labelWidths });
  expect(picture.cards).toEqual(cards);
  return picture;
}

function spotOf(picture: Picture, id: string): LabelSpot {
  return picture.lines.find((l) => l.id === id)!.label!;
}

function pointsOf(picture: Picture, id: string): Point[] {
  return flattened(picture.lines.find((l) => l.id === id)!.route);
}

/** How far `spot` is from the line `id`. */
function off(picture: Picture, id: string, spot: Point): number {
  return distanceTo(spot, pointsOf(picture, id));
}

/** Whether a label `width` wide and as high as its text (12 px) meets the box at `x`, `y`. */
function covers(spot: Point, width: number, [x, y]: readonly [number, number], box = CARD as { width: number; height: number }): boolean {
  return Math.abs(spot.x - x - box.width / 2) < (width + box.width) / 2 &&
    Math.abs(spot.y - y - box.height / 2) < (12 + box.height) / 2;
}

/** Whether two labels, by their spots and widths, cover one another. */
const meet = (p: Point, w: number, q: Point, v: number) => Math.abs(p.x - q.x) < (w + v) / 2 && Math.abs(p.y - q.y) < 12;

describe("labels (D22)", () => {
  test("a label sits on the middle of its line", () => {
    const picture = pictureOf(mapOf([1, 2], [[1, 2]]), { 1: [0, 0], 2: [500, 0] }, { "1-2": 60 });
    // Halfway between the cards, on a straight line between their middles.
    const { x, y, shift } = spotOf(picture, "1-2");
    expect(x).toBeCloseTo(334, 0);
    expect(y).toBeCloseTo(32, 0);
    expect(shift).toEqual([0, 0]);
  });

  test("it slides along its line past a card, only as far as it has to", () => {
    // The line runs straight down, 20 px left of card 3, which is level with its middle.
    const places: Places = { 1: [0, 0], 2: [0, 500], 3: [104, 250] };
    const map = mapOf([1, 2, 3], [[1, 2]]);
    const narrow = spotOf(pictureOf(map, places, { "1-2": 30 }), "1-2");
    expect([narrow.x, narrow.y]).toEqual([84, 282]);
    const picture = pictureOf(map, places, { "1-2": 60 });
    const spot = spotOf(picture, "1-2");
    expect(off(picture, "1-2", spot)).toBeLessThan(0.5);
    expect(covers(spot, 60, places[3])).toBe(false);
    expect(Math.abs(spot.y - 282)).toBeLessThan(60);
  });

  test("it goes beside its line where there is no room on it", () => {
    // Four cards 20 px right of the line, all the way down.
    const beside: Places = { 3: [104, 60], 4: [104, 125], 5: [104, 190], 6: [104, 255] };
    const places: Places = { 1: [0, 0], 2: [0, 300], ...beside };
    const picture = pictureOf(mapOf([1, 2, 3, 4, 5, 6], [[1, 2]]), places, { "1-2": 60 });
    const spot = spotOf(picture, "1-2");
    for (const [id, at] of Object.entries(places)) expect(covers(spot, 60, at), id).toBe(false);
    // Left of the line, and close to it.
    expect(spot.x + 30).toBeLessThan(84);
    expect(spot.x + 30).toBeGreaterThan(74);
  });

  test("it goes above or below two cards too close together to have it between them", () => {
    const places: Places = { 1: [0, 0], 2: [206, 0] };
    const spot = spotOf(pictureOf(mapOf([1, 2], [[1, 2]]), places, { "1-2": 60 }), "1-2");
    for (const at of Object.values(places)) expect(covers(spot, 60, at)).toBe(false);
    // Still right at the gap between them.
    expect(spot.x).toBeCloseTo(187, 0);
    expect(Math.abs(spot.y - 32)).toBeLessThan(55);
  });

  test("labels of lines that cross keep clear of each other, and then of the other line", () => {
    const places: Places = { 1: [0, 0], 2: [600, 400], 3: [600, 0], 4: [0, 400] };
    const picture = pictureOf(mapOf([1, 2, 3, 4], [[1, 2], [3, 4]]), places, { "1-2": 80, "3-4": 80 });
    const [p, q] = [spotOf(picture, "1-2"), spotOf(picture, "3-4")];
    expect(meet(p, 80, q, 80)).toBe(false);
    for (const [spot, own, other] of [[p, "1-2", "3-4"], [q, "3-4", "1-2"]] as const) {
      expect(off(picture, own, spot)).toBeLessThan(0.5);
      expect(pointsOf(picture, other).some((o) => covers(spot, 80, [o.x, o.y], { width: 0, height: 0 }))).toBe(false);
    }
  });
});

describe("labels of connections between the same two systems (D19)", () => {
  const parallel = (ids: string[], more: number[] = []) =>
    ({ ...mapOf([1, 2, ...more]), connections: ids.map((id) => ({ ...link(1, 2), id })) });

  test.each([
    ["side by side", { 1: [0, 0], 2: [600, 0] }],
    ["one above the other", { 1: [0, 0], 2: [0, 400] }],
    ["close together", { 1: [0, 0], 2: [0, 120] }],
    // There is no room on the right one, but beside it a label would be on the other.
    ["with cards all along", { 1: [0, 0], 2: [0, 300], 3: [125, 60], 4: [125, 125], 5: [125, 190], 6: [125, 255] }],
  ] as [string, Places][])("each is on its own curve, %s", (_, places) => {
    const ids = "3" in places ? ["a", "b"] : ["a", "b", "c"];
    const more = Object.keys(places).map(Number).filter((id) => id > 2);
    const picture = pictureOf(parallel(ids, more), places, { a: 60, b: 60, c: 60 });
    for (const id of ids) {
      const spot = spotOf(picture, id);
      expect(off(picture, id, spot), id).toBeLessThan(0.5);
      for (const other of ids) if (other !== id) expect(off(picture, other, spot), `${id}, ${other}`).toBeGreaterThan(5);
    }
  });
});

describe("a label when time passes (D23)", () => {
  // Two lines that cross in their middles, and one far away.
  const places: Places = { 1: [0, 0], 2: [600, 400], 3: [600, 0], 4: [0, 400], 5: [-600, 0] };
  const map = mapOf([1, 2, 3, 4, 5], [[1, 2], [3, 4], [1, 5]]);
  const spots = (p: Picture) => p.lines.map((l) => [l.id, l.label]);

  test("keeps its spot when only the text changes, longer or shorter, even if the longer one covers another", () => {
    const first = pictureOf(map, places, { "1-2": 40, "3-4": 40 });
    const later: Widths[] = [{ "1-2": 400, "3-4": 400 }, { "1-2": 10, "3-4": 90, "1-5": 60 }, {}];
    for (const labelWidths of later) {
      const next = web(first, map, { labelWidths });
      expect(spots(next)).toEqual(spots(first));
      // The pictures that follow go on from there.
      expect(spots(web(next, map, { labelWidths: { "1-2": 40, "3-4": 40 } }))).toEqual(spots(first));
    }
  });

  test("a line without a text has a spot too, clear of cards and labels, for when it gets one", () => {
    const first = pictureOf(map, places, { "1-2": 80 });
    const [p, q] = [spotOf(first, "1-2"), spotOf(first, "3-4")];
    // It doesn't push the label that is there from the crossing any further than the line does.
    expect(p).toEqual(spotOf(pictureOf(map, places, { "1-2": 80 }), "1-2"));
    expect(meet(p, 80, q, 30)).toBe(false);
    for (const at of Object.values(places)) expect(covers(q, 30, at)).toBe(false);
    expect(spotOf(web(first, map, { labelWidths: { "1-2": 80, "3-4": 30 } }), "3-4")).toEqual(q);
  });

  test("keeps its spot when something changes elsewhere, whatever its text says by then", () => {
    const first = pictureOf(map, places, { "1-2": 90, "3-4": 90 });
    // System 6 is new. It isn't connected, so no line changes.
    const more = mapOf([1, 2, 3, 4, 5, 6], [[1, 2], [3, 4], [1, 5]]);
    const next = web(first, more, { labelWidths: { "1-2": 20, "3-4": 20 } });
    expect(spots(next)).toEqual(spots(first));
    // Drawn afresh, they'd be somewhere else.
    expect(spotOf(web({ ...first, lines: [] }, more, { labelWidths: { "1-2": 20, "3-4": 20 } }), "3-4")).not.toEqual(spotOf(first, "3-4"));
  });

  test("makes way when a card or label has come to be where it is", () => {
    const line = mapOf([1, 2], [[1, 2]]);
    const first = pictureOf(line, { 1: [0, 0], 2: [0, 500] }, { "1-2": 60 });
    // Card 3 is 20 px right of the line's middle, and card 4 is new.
    const cards = { ...first.cards, 3: { x: 104, y: 250 } };
    const next = web({ ...first, cards }, mapOf([1, 2, 3, 4], [[1, 2]]), { labelWidths: { "1-2": 60 } });
    expect(covers(spotOf(first, "1-2"), 60, [104, 250])).toBe(true);
    expect(covers(spotOf(next, "1-2"), 60, [104, 250])).toBe(false);
  });
});

test("the line to a hub's folded dead ends has no label, one to an unknown system has", () => {
  const map = mapOf([1, 2], [[1, 2]], { unknowns: [{ system: 1, sig_id: "ABC-123" }], dead_ends: [{ hub: 1, systems: [2] }] });
  const { lines } = web(null, map, { labelWidths: { "unknown:1/ABC-123": 40, "group:1": 40 } });
  expect(lines.map((l) => [l.id, l.label !== null])).toEqual([["group:1", false], ["unknown:1/ABC-123", true]]);
});
