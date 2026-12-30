import { describe, expect, test } from "vitest";
import type { Point } from "../picture";
import { mapOf } from "./bench/handMade";
import { broken, brokenBy, drawingOf, drawnOf } from "./bench/rules";
import { score } from "./bench/score";
import { web, type Picture, type WebMap } from "./web";

const tidyUp = (previous: Picture, map: WebMap) => web(previous, map, { tidyUp: true });
/** Picture `p` with some cards elsewhere, as if other updates had put them there. */
const withCards = (p: Picture, cards: Record<string, Point>): Picture => ({ ...p, cards: { ...p.cards, ...cards } });
const faults = (map: WebMap, picture: Picture) => {
  const { crossings, behind } = score(drawnOf(map, picture));
  return crossings + behind;
};

// A loop of 1 to 5 with a branch, a second chain with a home, one without, and two single systems.
const links: [number, number][] = [[1, 2], [2, 3], [3, 4], [4, 5], [5, 1], [3, 6], [6, 7], [11, 12], [12, 13], [21, 22]];
const map = mapOf([1, 2, 3, 4, 5, 6, 7, 11, 12, 13, 21, 22, 31, 32], links, { homes: [1, 11] });
const drawn = web(null, map);
const [first, second] = [[1, 2, 3, 4, 5, 6, 7], [11, 12, 13]];

/** `cards` with those of `ids` mirrored where they are: left to right if `x` is -1, top to bottom if `y` is. */
function mirrored(cards: Record<string, Point>, ids: number[], [x, y]: number[]): Record<string, Point> {
  const at = ids.map((id) => cards[id]);
  const flip = (axis: "x" | "y", way: number, p: Point) =>
    way === 1 ? p[axis] : Math.min(...at.map((q) => q[axis])) + Math.max(...at.map((q) => q[axis])) - p[axis];
  return { ...cards, ...Object.fromEntries(ids.map((id, i) => [id, { x: flip("x", x, at[i]), y: flip("y", y, at[i]) }])) };
}

describe("a tidy up (D46)", () => {
  test("draws the map from scratch, homes included, and says so", () => {
    // 2 and 5 swapped: the loop crosses itself. Home 11 is a bit off its place.
    const { 2: two, 5: five, 11: home } = drawn.cards;
    const crossed = web(withCards(drawn, { 2: five, 5: two, 11: { x: home.x, y: home.y + 10 } }), map);
    expect(faults(map, crossed)).toBeGreaterThan(0);
    const tidy = tidyUp(crossed, map);
    expect(tidy.tidiedUp).toBe(true);
    expect(faults(map, tidy)).toBe(0);
    expect(tidy.cards).toEqual(drawn.cards);
  });

  test.each([[1, 1], [-1, 1], [1, -1], [-1, -1]])(
    "mirrors a chain (%i, %i) if that leaves its cards nearest to where they were", (...way) => {
      const before = mirrored(drawn.cards, first, way);
      // Moved as a whole, and with two cards swapped, so that something is wrong with it.
      const elsewhere = Object.fromEntries(first.map((id) => [id, { x: before[id].x - 700, y: before[id].y + 40 }]));
      const crossed = web(withCards(drawn, { ...elsewhere, 2: elsewhere[5], 5: elsewhere[2] }), map);
      expect(faults(map, crossed)).toBeGreaterThan(0);
      const tidy = tidyUp(crossed, map);
      expect(tidy.cards).toEqual(before);
      expect(broken(drawingOf(map, tidy))).toEqual([]);
    });

  test("mirrors each chain its own way, and neither their order nor the rows of single systems", () => {
    const before = mirrored(mirrored(drawn.cards, first, [-1, 1]), second, [1, -1]);
    const crossed = web(withCards(drawn, { ...before, 2: before[5], 5: before[2] }), map);
    expect(tidyUp(crossed, map).cards).toEqual(before);
  });
});

describe("a tidy up that finds nothing better (D47)", () => {
  test("keeps the current picture and says so if the new one is the same", () => {
    const same = tidyUp(drawn, map);
    expect(same).toEqual({ ...drawn, placed: {}, tries: same.tries, fromScratch: false });
    expect(same.tidiedUp).toBe(false);
  });

  test("a second one right after the first is one, also if that mirrored the picture", () => {
    const before = mirrored(drawn.cards, first, [-1, 1]);
    const tidy = tidyUp(web(withCards(drawn, { ...before, 2: before[5], 5: before[2] }), map), map);
    expect(tidy.tidiedUp).toBe(true);
    const again = tidyUp(tidy, map);
    expect(again.tidiedUp).toBe(false);
    expect(again.cards).toEqual(tidy.cards);
  });

  /**
   * `n` systems in a row and `n` in a column, every one of a row connected to
   * every one of the column: drawn like this with the fewest crossings there
   * can be (Zarankiewicz; proven for six).
   */
  const cross = (n: number) => {
    const at = (i: number) => 400 * (i < Math.floor(n / 2) ? i - Math.floor(n / 2) : i - Math.floor(n / 2) + 1);
    const all = Array.from({ length: n }, (_, i) => i);
    const map = mapOf(all.flatMap((i) => [i + 1, i + 21]), all.flatMap((i) => all.map((k): [number, number] => [i + 1, k + 21])));
    const cards = Object.fromEntries(all.flatMap((i) => [[i + 1, { x: at(i), y: 0 }], [i + 21, { x: 0, y: at(i) }]]));
    return { map, picture: web({ ...web(null, map), cards, lines: [] }, map) };
  };

  test("keeps the current picture if the new one has more faults", () => {
    const { map, picture } = cross(6);
    expect(faults(map, picture)).toBe(36);
    // What this test needs: a map the web can't draw as well as this from scratch.
    expect(faults(map, web(null, map))).toBeGreaterThan(36);
    const same = tidyUp(picture, map);
    expect(same).toEqual({ ...picture, tries: same.tries });
    expect(same.tidiedUp).toBe(false);
  });

  test("but with equally many the new one is used", () => {
    const { map, picture } = cross(3);
    expect(faults(map, picture)).toBe(1);
    const tidy = tidyUp(picture, map);
    expect(faults(map, tidy)).toBe(1);
    expect(tidy.tidiedUp).toBe(true);
    expect(tidy.cards).not.toEqual(picture.cards);
  });

  test("a change since the current picture is in the next one either way (D49)", () => {
    const more = mapOf([...map.systems.map((s) => s.id), 8], [...links, [7, 8]], { homes: [1, 11] });
    // Found something better: everything is where a first drawing of the changed map has it, but for the way round.
    const { 2: two, 5: five } = drawn.cards;
    const tidy = tidyUp(web(withCards(drawn, { 2: five, 5: two }), map), more);
    expect(tidy.tidiedUp).toBe(true);
    const anew = web(null, more).cards;
    expect([[1, 1], [-1, 1], [1, -1], [-1, -1]].flatMap((one) =>
      [[1, 1], [1, -1]].map((other) => mirrored(mirrored(anew, [...first, 8], one), second, other)))).toContainEqual(tidy.cards);
    // Nothing better: the change is an ordinary update.
    const { map: tangled, picture } = cross(6);
    const single = { ...tangled, systems: [...tangled.systems, { id: 99 }] };
    const kept = tidyUp(picture, single);
    expect(kept.tidiedUp).toBe(false);
    expect(kept).toEqual({ ...web(picture, single), tries: kept.tries });
    expect(kept.cards).toMatchObject(picture.cards);
  });
});

/** The cards in both pictures that aren't where they were. */
const moved = (before: Picture, after: Picture) =>
  Object.keys(before.cards).filter((id) => id in after.cards &&
    (before.cards[id].x !== after.cards[id].x || before.cards[id].y !== after.cards[id].y));

// Hub 2 hangs on home 1, close around it a loop of 3 to 8, which has to make way for its dead ends.
const ends = [21, 22, 23, 24, 25, 26, 27, 28];
const shut = mapOf([1, 2, 3, 4, 5, 6, 7, 8, ...ends], [
  [1, 2], [1, 3], [3, 4], [4, 5], [5, 6], [6, 7], [7, 8], [8, 1], ...ends.map((e): [number, number] => [2, e]),
], { homes: [1], dead_ends: [{ hub: 2, systems: ends }] });
const open: WebMap = { ...shut, unfolded: [2] };
const folded = withCards(web(null, shut), {
  1: { x: 0, y: 0 }, 2: { x: 300, y: 0 }, "group:2": { x: 520, y: 0 },
  3: { x: 150, y: -200 }, 4: { x: 450, y: -200 }, 5: { x: 750, y: -100 },
  6: { x: 750, y: 100 }, 7: { x: 450, y: 200 }, 8: { x: 150, y: 200 },
});
const unfolded = web(folded, open);

describe("after a tidy up (D48)", () => {
  test("a system that comes back has no place to go back to", () => {
    const cut = mapOf(map.systems.map((s) => s.id).filter((id) => id !== 7), links.filter(([, b]) => b !== 7), { homes: [1, 11] });
    const far = { x: drawn.cards[6].x, y: 10_000 };
    const { 2: two, 5: five } = drawn.cards;
    const gone = web(web(withCards(drawn, { 2: five, 5: two, 7: far }), map), cut);
    expect(web(gone, map).cards[7]).toEqual(far);
    const tidy = tidyUp(gone, cut);
    expect(tidy.tidiedUp).toBe(true);
    const back = web(tidy, map);
    expect(Math.abs(back.cards[7].y - back.cards[6].y)).toBeLessThan(1000);
    // It is no new line, though, so nothing moves for it (R2).
    expect(moved(tidy, back)).toEqual([]);
  });

  test("an unfolded hub stays unfolded, and folding it puts its card beside it and moves no other", () => {
    expect(moved(folded, unfolded)).not.toEqual([]);
    const tidy = tidyUp(unfolded, open);
    expect(tidy.tidiedUp).toBe(true);
    expect(Object.keys(tidy.cards).sort()).toEqual(Object.keys(unfolded.cards).sort());
    const back = web(tidy, shut);
    expect(moved(tidy, back)).toEqual([]);
    expect(broken(drawingOf(shut, back))).toEqual([]);
    const [hub, card] = [back.cards[2], back.cards["group:2"]];
    expect(Math.hypot(card.x - hub.x, card.y - hub.y)).toBeLessThan(500);
  });

  test("a folded hub stays folded", () => {
    const { 4: four, 7: seven } = folded.cards;
    const tidy = tidyUp(withCards(folded, { 4: seven, 7: four }), shut);
    expect(tidy.tidiedUp).toBe(true);
    expect(Object.keys(tidy.cards).sort()).toEqual(Object.keys(folded.cards).sort());
  });
});

describe("undoing a tidy up (D52)", () => {
  const undo = (tidy: Picture, map: WebMap, before: Picture) => web(tidy, map, { undoTidyUp: before });
  // The first chain a bit off its place, home included, and crossing itself.
  const shifted = Object.fromEntries(first.map((id) => [id, { x: drawn.cards[id].x - 100, y: drawn.cards[id].y }]));
  const before = web(withCards(drawn, { ...shifted, 2: shifted[5], 5: shifted[2] }), map);
  const tidy = tidyUp(before, map);

  test("brings back the whole old picture, homes, lines and labels included", () => {
    expect(moved(before, tidy)).toContain("1");
    const back = undo(tidy, map, before);
    expect(back).toEqual(before);
    expect(back.tidiedUp).toBe(false);
  });

  test("a hub folds after it as if there had been no tidy up", () => {
    const back = undo(tidyUp(unfolded, open), open, unfolded);
    expect(web(back, shut).cards).toEqual(folded.cards);
    // Also if it was folded in between.
    expect(undo(web(tidyUp(unfolded, open), shut), shut, unfolded).cards).toEqual(folded.cards);
  });

  test("what has changed since is an ordinary update of the old picture", () => {
    const more = mapOf([...map.systems.map((s) => s.id), 8], [...links, [7, 8], [2, 6]], { homes: [1, 11] });
    const back = undo(web(tidy, more), more, before);
    expect(brokenBy({ was: map, previous: before, map: more, picture: back, earlier: new Set() })).toEqual([]);
    expect(back.cards).toHaveProperty("8");
    // 2-6 is a new line, so cards may move, but only for faults.
    expect(back.cards).toEqual(web(before, more).cards);
  });

  test("what came and went since moves nothing if it comes back (R2)", () => {
    const more = mapOf([...map.systems.map((s) => s.id), 8], [...links, [7, 8]], { homes: [1, 11] });
    const back = undo(web(web(tidy, more), map), map, before);
    expect(back.cards).toEqual(before.cards);
    // The loop still crosses itself: a new line would let cards move to undo that.
    expect(faults(map, back)).toBeGreaterThan(0);
    expect(moved(before, web(before, more))).not.toEqual([]);
    const again = web(back, more);
    expect(again.cards).toHaveProperty("8");
    expect(moved(back, again)).toEqual([]);
  });
});
