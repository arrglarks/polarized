import { describe, expect, test } from "vitest";
import { CARD, type Point } from "../picture";
import { link, mapOf } from "./bench/handMade";
import { broken, brokenBy, drawingOf } from "./bench/rules";
import { score } from "./bench/score";
import { web, type Picture, type WebMap } from "./web";

/** The pictures of `maps`, each following the one before. */
function played(...maps: WebMap[]): Picture[] {
  const pictures: Picture[] = [];
  for (const map of maps) pictures.push(web(pictures.at(-1) ?? null, map));
  return pictures;
}

/** Checks that every card of `before` that is still there is where it was. */
function expectStill(before: Picture, after: Picture): void {
  const both = Object.keys(before.cards).filter((id) => id in after.cards);
  expect(both.length).toBeGreaterThan(0);
  for (const id of both) expect(after.cards[id], id).toEqual(before.cards[id]);
}

const faults = (map: WebMap, picture: Picture) => {
  const { crossings, behind } = score(drawingOf(map, picture));
  return crossings + behind;
};
/** The free space between two cards, straight from one to the other. */
const gap = (p: Point, q: Point) =>
  Math.hypot(Math.max(0, Math.abs(p.x - q.x) - CARD.width), Math.max(0, Math.abs(p.y - q.y) - CARD.height));

describe("moving cards (D1, R1 to R4)", () => {
  // Home 1 and 2 with the line between them, 3 above it and 4 below.
  const start = mapOf([1, 2, 3, 4], [[1, 2], [2, 3], [2, 4]], { homes: [1] });
  const places = { 1: { x: 0, y: 0 }, 2: { x: 600, y: 0 }, 3: { x: 300, y: -200 }, 4: { x: 300, y: 200 } };
  const drawn: Picture = { ...web(null, start), cards: places };

  test("a new line that crosses another makes a card give way, but never a home", () => {
    const map = mapOf([1, 2, 3, 4], [[1, 2], [2, 3], [2, 4], [3, 4]], { homes: [1] });
    const after = web(drawn, map);
    expect(faults(map, { ...drawn, cards: places })).toBe(1);
    expect(faults(map, after)).toBe(0);
    expect(after.cards[1]).toEqual(places[1]);
    expect(broken(drawingOf(map, after))).toEqual([]);
  });

  test("without a new line nothing moves, whatever is wrong with the picture", () => {
    const connected = mapOf([1, 2, 3, 4], [[1, 2], [2, 3], [2, 4], [3, 4]], { homes: [1] });
    const crossed: Picture = { ...web(drawn, connected), cards: places };
    const second = { ...connected, connections: [...connected.connections, { ...link(3, 4), id: "another" }] };
    expect(web(crossed, second).cards).toEqual(places);
    const scanned = { ...connected, unknowns: [{ system: 3, sig_id: "ABC-123" }] };
    expectStill(crossed, web(crossed, scanned));
  });

  test("the same picture read back from a file gives the same next one", () => {
    const map = mapOf([1, 2, 3, 4, 5], [[1, 2], [2, 3], [2, 4], [3, 4], [3, 5]], { homes: [1] });
    expect(web(JSON.parse(JSON.stringify(drawn)), map)).toEqual(web(drawn, map));
  });

  test("many new cards at one system find room without moving any other (D5)", () => {
    const unknowns = Array.from({ length: 40 }, (_, i) => ({ system: 2, sig_id: `AAA-${100 + i}` }));
    const map = { ...start, unknowns };
    const after = web(drawn, map);
    expectStill(drawn, after);
    expect(broken(drawingOf(map, after))).toEqual([]);
  });
});

describe("an undone removal (D6)", () => {
  const unknowns = [{ system: 4, sig_id: "ABC-123" }];
  const links: [number, number][] = [[1, 2], [2, 3], [3, 4], [1, 5]];
  const whole = mapOf([1, 2, 3, 4, 5], links, { homes: [1], unknowns });
  const cut = mapOf([1, 2, 5], [[1, 2], [1, 5]], { homes: [1] });

  test("puts its systems and their unknown systems back exactly where they were", () => {
    const [before, without, back] = played(whole, cut, whole);
    expectStill(before, without);
    expect(back.cards).toEqual(before.cards);
  });

  test("does so after other changes, too", () => {
    const [before, , , back] = played(
      whole, cut, mapOf([1, 2, 5, 6], [[1, 2], [1, 5], [5, 6]], { homes: [1] }),
      mapOf([1, 2, 3, 4, 5, 6], [...links, [5, 6]], { homes: [1], unknowns }),
    );
    expectStill(before, back);
  });

  test("does so even if a new line that comes with it crosses its own", () => {
    // 3 hangs on 2, below the line between 1 and 4.
    const places = { 1: { x: 0, y: 0 }, 2: { x: 300, y: -200 }, 3: { x: 300, y: 200 }, 4: { x: 600, y: 0 } };
    const hung: [number, number][] = [[1, 2], [2, 3]];
    const before: Picture = { ...web(null, mapOf([1, 2, 3, 4], hung, { homes: [1, 4] })), cards: places };
    const without = web(before, mapOf([1, 2, 4], [[1, 2]], { homes: [1, 4] }));
    const map = mapOf([1, 2, 3, 4], [...hung, [1, 4]], { homes: [1, 4] });
    const back = web(without, map);
    expect(back.cards[3]).toEqual(places[3]);
    expect(faults(map, back)).toBe(0);
  });

  test("places a system like a new card if its place has been taken", () => {
    const [before, without] = played(whole, cut);
    // System 5 sits where 3 was by now.
    const taken: Picture = { ...without, cards: { ...without.cards, 5: before.cards[3] } };
    const back = web(taken, whole);
    expectStill(taken, back);
    expect(back.cards[3]).not.toEqual(before.cards[3]);
    expect(back.cards[4]).toEqual(before.cards[4]);
    expect(broken(drawingOf(whole, back))).toEqual([]);
  });

  test("counts a place as taken if a card of another chain is less than 90 px away", () => {
    const [before, without] = played(
      mapOf([1, 2, 3, 8, 9], [[1, 2], [2, 3], [8, 9]], { homes: [1] }),
      mapOf([1, 2, 8, 9], [[1, 2], [8, 9]], { homes: [1] }),
    );
    const { x, y } = before.cards[3];
    const near: Picture = { ...without, cards: { ...without.cards, 8: { x, y: y + CARD.height + 80 }, 9: { x, y: y + 400 } } };
    const map = mapOf([1, 2, 3, 8, 9], [[1, 2], [2, 3], [8, 9]], { homes: [1] });
    const back = web(near, map);
    expectStill(near, back);
    expect(back.cards[3]).not.toEqual(before.cards[3]);
    expect(gap(back.cards[3], back.cards[8])).toBeGreaterThanOrEqual(90);
  });

  test("is only that if the connection comes back: found another way, a system is new", () => {
    const [before, , found] = played(whole, cut, mapOf([1, 2, 3, 5], [[1, 2], [1, 5], [5, 3]], { homes: [1] }));
    expect(found.cards[3]).not.toEqual(before.cards[3]);
  });

  test("moves nothing if it brings back a line between two cards that stayed", () => {
    const loop: [number, number][] = [[1, 2], [2, 3], [3, 4]];
    const places = { 1: { x: 0, y: 0 }, 2: { x: 600, y: 300 }, 3: { x: 600, y: 0 }, 4: { x: 0, y: 300 } };
    const closed = mapOf([1, 2, 3, 4], [...loop, [4, 1]], { homes: [1] });
    const crossed: Picture = { ...web(null, closed), cards: places };
    const [open, back] = [web(crossed, mapOf([1, 2, 3, 4], loop, { homes: [1] }))].flatMap((p) => [p, web(p, closed)]);
    expect(faults(closed, back)).toBeGreaterThan(0);
    expect(open.cards).toEqual(places);
    expect(back.cards).toEqual(places);
  });
});

describe("an unknown system that becomes known (D4)", () => {
  const unknowns = [{ system: 2, sig_id: "ABC-123" }, { system: 2, sig_id: "DEF-456" }, { system: 1, sig_id: "ABC-123" }];
  const start = mapOf([1, 2], [[1, 2]], { homes: [1], unknowns });

  test("gives its place to the system whose connection claims its signature, also with several at once", () => {
    const [before, after] = played(start, {
      ...mapOf([1, 2, 7, 8, 9], [], { homes: [1] }),
      // The lowest system ID isn't the first signature's, and one connection
      // lists the systems the other way round. 9 claims nothing.
      connections: [link(1, 2), link(7, 2, "XYZ-789", "DEF-456"), link(2, 8, "ABC-123"), link(2, 9)],
      unknowns: [unknowns[2]],
    });
    expect(after.cards[7]).toEqual(before.cards["unknown:2/DEF-456"]);
    expect(after.cards[8]).toEqual(before.cards["unknown:2/ABC-123"]);
    expectStill(before, after);
  });

  test("does so even if its line is crossed, which other cards then make way for", () => {
    const map = mapOf([1, 2, 4], [[1, 2], [1, 4]], { homes: [1, 4], unknowns: [{ system: 2, sig_id: "ABC-123" }] });
    const cards = { 1: { x: 0, y: 0 }, 2: { x: 300, y: -200 }, 4: { x: 600, y: 0 }, "unknown:2/ABC-123": { x: 300, y: 200 } };
    const known = { ...mapOf([1, 2, 3, 4], [], { homes: [1, 4] }), connections: [link(1, 2), link(1, 4), link(2, 3, "ABC-123")] };
    const after = web({ ...web(null, map), cards }, known);
    expect(after.cards[3]).toEqual(cards["unknown:2/ABC-123"]);
    expect(faults(known, after)).toBe(0);
  });

  test("moves nothing if that system is on the map already", () => {
    const map = mapOf([1, 2, 3], [[1, 2], [2, 3]], { homes: [1], unknowns: [{ system: 3, sig_id: "ABC-123" }] });
    const cards = { 1: { x: 0, y: 0 }, 2: { x: 300, y: 200 }, 3: { x: 600, y: 0 }, "unknown:3/ABC-123": { x: 900, y: 0 } };
    const before: Picture = { ...web(null, map), cards };
    const after = web(before, { ...map, connections: [link(1, 2), link(2, 3), link(1, 3, null, "ABC-123")], unknowns: [] });
    expect(Object.keys(after.cards)).toHaveLength(3);
    expectStill(before, after);
  });
});

describe("chains and single systems", () => {
  test("a home added or taken away moves nothing (D9)", () => {
    const links: [number, number][] = [[1, 2], [2, 3], [4, 5]];
    const map = (homes: number[]) => mapOf([1, 2, 3, 4, 5, 6], links, { homes });
    const [before, ...after] = played(map([1]), map([5, 1]), map([5]), map([6, 5]), map([]));
    for (const picture of after) expect(picture.cards).toEqual(before.cards);
  });

  test("a chain that splits stays, even where its parts are nearer than chains may be placed (D9)", () => {
    const links: [number, number][] = [[1, 2], [2, 3], [3, 4]];
    const whole = mapOf([1, 2, 3, 4], links, { homes: [1, 4] });
    const places = { 1: { x: 0, y: 0 }, 2: { x: 300, y: 0 }, 3: { x: 300, y: 100 }, 4: { x: 0, y: 100 } };
    const before: Picture = { ...web(null, whole), cards: places };
    expect(web(before, mapOf([1, 2, 3, 4], [[1, 2], [3, 4]], { homes: [1, 4] })).cards).toEqual(places);
  });

  test("two chains with homes that get connected stay, but for what undoes a fault (D10)", () => {
    const links: [number, number][] = [[1, 2], [1, 3], [4, 5], [4, 6]];
    const map = mapOf([1, 2, 3, 4, 5, 6], [...links, [2, 5]], { homes: [1, 4] });
    const [before, after] = played(mapOf([1, 2, 3, 4, 5, 6], links, { homes: [1, 4] }), map);
    expect(after.cards[1]).toEqual(before.cards[1]);
    expect(after.cards[4]).toEqual(before.cards[4]);
    if (faults(map, before) === 0) expectStill(before, after);
    expect(faults(map, after)).toBe(0);
  });

  test("a chain that appears later goes below everything (D7)", () => {
    const [before, after] = played(
      mapOf([1, 2, 3, 4, 5], [[1, 2]], { homes: [1] }),
      mapOf([1, 2, 3, 4, 5, 6, 7, 8], [[1, 2], [6, 7], [7, 8]], { homes: [1] }),
    );
    expectStill(before, after);
    const low = Math.max(...Object.values(before.cards).map((p) => p.y));
    for (const id of [6, 7, 8]) expect(after.cards[id].y).toBeGreaterThanOrEqual(low + CARD.height + 90);
  });

  test("a home without a connection that comes later gets a place below with room to grow (D12)", () => {
    const [before, after] = played(
      mapOf([1, 2, 3], [[1, 2]], { homes: [1] }), mapOf([1, 2, 3, 9], [[1, 2]], { homes: [1, 9] }),
    );
    expectStill(before, after);
    const low = Math.max(...Object.values(before.cards).map((p) => p.y));
    expect(after.cards[9].y).toBeGreaterThanOrEqual(low + 2 * (CARD.height + 90));
  });

  test("a single system that comes later, such as a pinned one, takes the first free spot of the rows (D12)", () => {
    const map = (...singles: number[]) => mapOf([1, 2, ...singles], [[1, 2]], { homes: [1] });
    const [before, one, two, three] = played(
      map(11, 12, 13, 14, 15, 16, 17), map(11, 13, 14, 15, 16, 17), map(3, 11, 13, 14, 15, 16, 17), map(3, 4, 11, 13, 14, 15, 16, 17),
    );
    // Nothing closes up.
    expectStill(before, one);
    expectStill(one, two);
    expect(two.cards[3]).toEqual(before.cards[12]);
    expectStill(two, three);
    expect(three.cards[4]).toEqual({ x: before.cards[12].x, y: before.cards[17].y });
  });

  describe("a chain's leftmost card that becomes a single system is no row, wherever it stands (D9, D12)", () => {
    const below = (picture: Picture, ids: number[]) =>
      Math.max(...ids.map((id) => picture.cards[id].y)) + CARD.height + 90;
    // 2 is the chain's leftmost card, as far left as every chain starts, level with others or between them.
    const links: [number, number][] = [[1, 2], [1, 3], [1, 4]];
    const places = { 1: { x: 330, y: 200 }, 2: { x: 0, y: 200 }, 3: { x: 330, y: 0 }, 4: { x: 330, y: 420 } };
    const drawn: Picture = { ...web(null, mapOf([1, 2, 3, 4], links, { homes: [1] })), cards: places };
    const cutOff = (...singles: number[]) => mapOf([1, 2, 3, 4, ...singles], links.slice(1), { homes: [1] });

    test("later single systems go below its chain, in rows of their own", () => {
      const cut = web(drawn, cutOff());
      expect(cut.cards).toEqual(places);
      const one = web(cut, cutOff(11));
      expect(one.cards).toEqual({ ...places, 11: { x: 0, y: below(drawn, [1, 3, 4]) } });
      const two = web(one, cutOff(11, 12));
      expect(two.cards).toEqual({ ...one.cards, 12: { x: 258, y: one.cards[11].y } });
      // The first free spot is in those rows, too.
      expect(web(web(two, cutOff(12)), cutOff(12, 13)).cards[13]).toEqual(one.cards[11]);
    });

    test("also above it, or with other chains below", () => {
      const top = { ...places, 2: { x: 0, y: -300 } };
      expect(web(web({ ...drawn, cards: top }, cutOff()), cutOff(11)).cards[11].y).toBe(below(drawn, [1, 3, 4]));
      const other = (...singles: number[]) =>
        mapOf([1, 2, 3, 4, 21, 22, ...singles], [...links.slice(1), [21, 22]], { homes: [1] });
      const cards = { ...places, 21: { x: 0, y: 700 }, 22: { x: 330, y: 700 } };
      expect(web(web({ ...drawn, cards }, other()), other(11)).cards[11]).toEqual({ x: 0, y: 700 + CARD.height + 90 });
    });

    test("with the rest of its chain gone it may start the rows, below the chains there are", () => {
      const all = mapOf([1, 2, 3, 4, 21, 22], [...links, [21, 22]], { homes: [21] });
      const gone = (...singles: number[]) => mapOf([2, 21, 22, ...singles], [[21, 22]], { homes: [21] });
      const at = (y: number): Picture["cards"] => ({ ...places, 21: { x: 0, y }, 22: { x: 330, y } });
      const drawnAt = (y: number): Picture => ({ ...web(null, all), cards: at(y) });
      expect(web(web(drawnAt(-300), gone()), gone(11)).cards[11]).toEqual({ x: 258, y: places[2].y });
      expect(web(web(drawnAt(700), gone()), gone(11)).cards[11]).toEqual({ x: 0, y: 700 + CARD.height + 90 });
    });
  });

  test("with the rows empty, the next single system starts new ones below everything", () => {
    const [before, after] = played(mapOf([1, 2], [[1, 2]], { homes: [1] }), mapOf([1, 2, 3], [[1, 2]], { homes: [1] }));
    expect(after.cards[3]).toEqual({ x: 0, y: Math.max(before.cards[1].y, before.cards[2].y) + CARD.height + 90 });
  });
});

describe("after being away (D32)", () => {
  const chain = (n: number, from = 1): [number, number][] => Array.from({ length: n - 1 }, (_, i) => [from + i, from + i + 1]);
  const ids = (n: number, from = 1) => Array.from({ length: n }, (_, i) => from + i);
  const before = web(null, mapOf(ids(5), chain(5), { homes: [3] }));

  const away = { away: true };

  test("with half of the systems known, it is an update like any other", () => {
    const map = mapOf(ids(10), chain(10), { homes: [3] });
    expectStill(before, web(before, map, away));
  });

  test("with fewer, the map is drawn from scratch", () => {
    const map = mapOf(ids(11), chain(11), { homes: [3] });
    const after = web(before, map, away);
    expect(after.cards).toEqual(web(null, map).cards);
  });

  test("a large update to a tiny map is drawn from scratch then, but not while the map is shown", () => {
    // Two homes, and all at once 30 systems past them with loops among them.
    const tiny = mapOf([1, 2, 3], [[1, 2], [2, 3]], { homes: [1, 3] });
    const links: [number, number][] = [[1, 2], [2, 3], [3, 4], ...chain(30, 4), [10, 25], [6, 15], [20, 32], [1, 33]];
    const map = mapOf(ids(33), links, { homes: [1, 3] });
    const drawn = web(null, tiny);
    const gone = web(drawn, map, away);
    expect(gone.cards).toEqual(web(null, map).cards);

    const shown = web(drawn, map);
    const update = { was: tiny, previous: drawn, map, picture: shown, earlier: new Set<string>() };
    expect(brokenBy(update)).toEqual([]);
    expect(shown.cards[1]).toEqual(drawn.cards[1]);
    expect(shown.cards[3]).toEqual(drawn.cards[3]);
    expect(faults(map, shown)).toBe(0);
  });

  test("with nothing left of the last picture, it is a first drawing even while shown", () => {
    const map = mapOf(ids(20), chain(20), { homes: [3] });
    expect(web(web(null, mapOf([])), map).cards).toEqual(web(null, map).cards);
  });

  test("what had gone before then isn't put back, but its connections aren't new", () => {
    const cut = web(before, mapOf(ids(4), chain(4), { homes: [3] }));
    expect(Object.keys(cut.removed.cards)).toEqual(["5"]);
    const after = web(cut, mapOf([...ids(4), ...ids(6, 11)], [...chain(4), ...chain(6, 11)], { homes: [3] }), away);
    expect(after.removed).toEqual({ connections: ["4-5"], cards: {} });
  });

  test("unknown systems don't count", () => {
    const unknowns = ids(12).map((i) => ({ system: 5, sig_id: `AAA-${100 + i}` }));
    expectStill(before, web(before, mapOf(ids(5), chain(5), { homes: [3], unknowns }), away));
  });

  test("systems that are back or come out from under a hub's card were known", () => {
    const large = mapOf(ids(9), chain(9), { homes: [1] });
    const [full, cut] = played(large, mapOf([1, 2], chain(2), { homes: [1] }));
    expect(web(cut, large, away).cards).toEqual(full.cards);

    const ends = ids(8, 11);
    const hub = mapOf([1, 2, ...ends], [[1, 2], ...ends.map((e): [number, number] => [2, e])], {
      homes: [1], dead_ends: [{ hub: 2, systems: ends }],
    });
    const folded = web(null, hub);
    const unfolded = web(folded, { ...hub, unfolded: [2] }, away);
    expect(unfolded.cards[1]).toEqual(folded.cards[1]);
    expect(Object.keys(unfolded.cards)).toHaveLength(10);
  });
});
