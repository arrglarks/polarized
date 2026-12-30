import { describe, expect, test } from "vitest";
import type { Point } from "../picture";
import { link, mapOf } from "./bench/handMade";
import { broken, brokenBy, drawingOf } from "./bench/rules";
import { score } from "./bench/score";
import type { UnfoldedHub } from "./hubs";
import { web, type Picture, type WebMap } from "./web";

/** The pictures of `maps`, each following the one before, the first of them `first`. */
function playedFrom(first: Picture, ...maps: WebMap[]): Picture[] {
  const pictures = [first];
  for (const map of maps) pictures.push(web(pictures.at(-1)!, map));
  return pictures;
}

/** The cards in both pictures that aren't where they were. */
const moved = (before: Picture, after: Picture) =>
  Object.keys(before.cards).filter((id) => id in after.cards &&
    (before.cards[id].x !== after.cards[id].x || before.cards[id].y !== after.cards[id].y));

const faults = (map: WebMap, picture: Picture) => {
  const { crossings, behind } = score(drawingOf(map, picture));
  return crossings + behind;
};
/** Picture `p` with some cards elsewhere, as if other updates had put them there. */
const withCards = (p: Picture, cards: Record<string, Point>): Picture => ({ ...p, cards: { ...p.cards, ...cards } });
const without = <T>(all: Record<string, T>, id: string) => Object.fromEntries(Object.entries(all).filter(([key]) => key !== id));

// Hub 2 hangs on home 1, close around it a loop of 3 to 8.
const ends = [21, 22, 23, 24, 25, 26, 27, 28];
const links: [number, number][] = [
  [1, 2], [1, 3], [3, 4], [4, 5], [5, 6], [6, 7], [7, 8], [8, 1], ...ends.map((e): [number, number] => [2, e]),
];
const systems = [1, 2, 3, 4, 5, 6, 7, 8, ...ends];
/** The map with these systems and connections more, hub 2 folded. */
const ring = (more: [number, number][] = [], rest: Partial<WebMap> = {}) =>
  mapOf([...systems, ...more.map(([, b]) => b)], [...links, ...more], {
    homes: [1], dead_ends: [{ hub: 2, systems: ends }], ...rest,
  });
const open = (map: WebMap, ...hubs: number[]): WebMap => ({ ...map, unfolded: hubs });
const cards = {
  1: { x: 0, y: 0 }, 2: { x: 300, y: 0 }, "group:2": { x: 520, y: 0 },
  3: { x: 150, y: -200 }, 4: { x: 450, y: -200 }, 5: { x: 750, y: -100 },
  6: { x: 750, y: 100 }, 7: { x: 450, y: 200 }, 8: { x: 150, y: 200 },
};
const folded: Picture = { ...web(null, ring()), cards };
const unfolded = web(folded, open(ring(), 2));
const madeWay = moved(folded, unfolded);

describe("unfolding a hub (D14)", () => {
  test("cards make way for the fan, but neither the hub nor a home", () => {
    expect(brokenBy({ was: ring(), previous: folded, map: open(ring(), 2), picture: unfolded, earlier: new Set() })).toEqual([]);
    expect(Object.keys(unfolded.cards)).toHaveLength(16);
    expect(madeWay).not.toEqual([]);
    expect(madeWay).not.toContain("1");
    expect(madeWay).not.toContain("2");
    expect(faults(open(ring(), 2), unfolded)).toBe(0);
  });

  test("the picture says which cards made way, from where and to where", () => {
    expect(unfolded.unfolded).toHaveLength(1);
    expect(unfolded.unfolded[0].hub).toBe(2);
    expect(unfolded.unfolded[0].madeWay).toEqual(Object.fromEntries(madeWay.map((id) =>
      [id, { from: folded.cards[id], to: unfolded.cards[id] }])));
  });

  test("a hub with free room around it opens without moving anything", () => {
    const map = mapOf([1, 2, ...ends], [[1, 2], ...ends.map((e): [number, number] => [2, e])], {
      homes: [1], dead_ends: [{ hub: 2, systems: ends }],
    });
    const [before, after, back] = playedFrom(web(null, map), open(map, 2), map);
    expect(moved(before, after)).toEqual([]);
    expect(back.cards).toEqual(before.cards);
  });
});

describe("folding it again (D15)", () => {
  test("brings back exactly the old picture", () => {
    expect(web(unfolded, ring()).cards).toEqual(cards);
  });

  test("does so even if the old picture had more faults", () => {
    // 3 and 7 are connected right through the hub's line and card.
    const crossed = ring();
    const more = { ...crossed, connections: [...crossed.connections, link(3, 7)] };
    const before: Picture = { ...web(null, more), cards };
    const [, after, back] = playedFrom(before, open(more, 2), more);
    expect(faults(more, back)).toBeGreaterThan(0);
    expect(moved(before, after)).not.toEqual([]);
    expect(back.cards).toEqual(cards);
  });

  test("with a system added in between, all that made way goes back, and the new one stays", () => {
    const more = ring([[5, 9]]);
    const added = withCards(web(unfolded, open(more, 2)), { ...unfolded.cards, 9: { x: 1100, y: -100 } });
    expect(web(added, more).cards).toEqual({ ...cards, 9: { x: 1100, y: -100 } });
  });

  test("a card that something has moved since stays, and the others go back", () => {
    const [id] = madeWay;
    const { x, y } = cards[id as unknown as keyof typeof cards];
    // Still near its old place, so that nothing else is in its way.
    const elsewhere = { x: x + 10, y };
    const back = web(withCards(unfolded, { [id]: elsewhere }), ring());
    expect(back.cards).toEqual({ ...cards, [id]: elsewhere });
  });

  test("the folded card goes beside the hub if its place was taken, and moves nothing", () => {
    const more = ring([[2, 9]]);
    const taken = withCards(web(unfolded, open(more, 2)), { ...unfolded.cards, 9: { x: 530, y: 10 } });
    const back = web(taken, more);
    expect(back.cards[9]).toEqual({ x: 530, y: 10 });
    expect(back.cards["group:2"]).not.toEqual(cards["group:2"]);
    expect(broken(drawingOf(more, back))).toEqual([]);
  });

  test("so it does if the hub was unfolded when the map was drawn from scratch", () => {
    const drawn = web(null, open(ring(), 2));
    const back = web(drawn, ring());
    expect(moved(drawn, back)).toEqual([]);
    expect(broken(drawingOf(ring(), back))).toEqual([]);
  });

  test("a restart counts as folding, also with something missed", () => {
    // What went is remembered only while the app runs (D6).
    const read: Picture = { ...JSON.parse(JSON.stringify(unfolded)), removed: { connections: [], cards: {} } };
    expect(web(read, ring(), { away: true }).cards).toEqual(cards);
    const { 9: found, ...others } = web(read, ring([[5, 9]]), { away: true }).cards;
    expect(found).toBeDefined();
    expect(others).toEqual(cards);
  });

  test("a hub cut off and brought back while unfolded has its fan again, and folds as before", () => {
    const cut = mapOf([1, 3, 4, 5, 6, 7, 8], links.filter(([a, b]) => a !== 2 && b !== 2), { homes: [1] });
    const [, , back, again] = playedFrom(unfolded, open(cut, 2), open(ring(), 2), ring());
    expect(back.cards).toEqual(unfolded.cards);
    expect(again.cards).toEqual(cards);
  });
});

describe("what goes back, on a small map (D15)", () => {
  // Below the line from home 1 to hub 2, card 3 has made way for the fan of 2.
  // Hub 9 is above it.
  const small = (more: [number, number][] = [], rest: Partial<WebMap> = {}) => mapOf(
    [1, 2, 3, 9, 21, 22, 91, 92, ...more.map(([, b]) => b)],
    [[1, 2], [1, 3], [1, 9], [2, 21], [2, 22], [9, 91], [9, 92], ...more],
    { homes: [1], dead_ends: [{ hub: 2, systems: [21, 22] }, { hub: 9, systems: [91, 92] }], ...rest },
  );
  const old = {
    1: { x: 0, y: 0 }, 2: { x: 600, y: 0 }, 3: { x: 300, y: 250 }, 9: { x: 600, y: -400 },
    "group:2": { x: 900, y: 0 }, "group:9": { x: 900, y: -400 },
  };
  const way = { from: old[3], to: { x: 0, y: 400 } };
  const fan = { 21: { x: 900, y: -100 }, 22: { x: 900, y: 100 } };
  const fan9 = { 91: { x: 900, y: -500 }, 92: { x: 900, y: -300 } };
  const offset = { x: 300, y: 0 };
  /** What is remembered of hub 2 and of hub 9. */
  const two = (more: Partial<UnfoldedHub> = {}): UnfoldedHub =>
    ({ hub: 2, turn: 1, card: offset, out: ["21", "22"], madeWay: { 3: way }, same: true, ...more });
  const nine = (more: Partial<UnfoldedHub> = {}): UnfoldedHub =>
    ({ hub: 9, turn: 2, card: offset, out: ["91", "92"], madeWay: {}, same: true, ...more });
  /** The picture of `map` with its cards at `at`, or else where they were at first. */
  const pictureOf = (map: WebMap, at: Record<string, Point>, memory: UnfoldedHub[]): Picture => {
    const drawn = web(null, map);
    const places: Record<string, Point> = { ...old, ...fan, ...fan9, ...at };
    return { ...drawn, cards: Object.fromEntries(Object.keys(drawn.cards).map((id) => [id, places[id]])), unfolded: memory };
  };
  // The line of 5 runs behind the old place of 3.
  const five = { x: 0, y: 520 };

  test("all that made way does if it leaves no more faults", () => {
    const more = small([[2, 5]]);
    const added = withCards(web(pictureOf(open(small(), 2), { 3: way.to }, [two()]), open(more, 2)), { 5: { x: 600, y: 400 } });
    expect(web(added, more).cards).toEqual({ ...old, 5: { x: 600, y: 400 } });
  });

  test("nothing does if it leaves more faults", () => {
    const more = small([[2, 5]]);
    const added = withCards(web(pictureOf(open(small(), 2), { 3: way.to }, [two()]), open(more, 2)), { 5: five });
    expect(web(added, more).cards).toEqual({ ...old, 3: way.to, 5: five });
  });

  test("nor if it would land on another card", () => {
    const more = small([[3, 5]]);
    // Only a corner of it, where no line is behind anything.
    const at = { x: 420, y: 300 };
    const added = withCards(web(pictureOf(open(small(), 2), { 3: way.to }, [two()]), open(more, 2)), { 5: at });
    expect(web(added, more).cards).toEqual({ ...old, 3: way.to, 5: at });
  });

  test("a dead end whose character has left counts as a change, too", () => {
    const map = small([[2, 5]]);
    const at = { 3: way.to, 5: five };
    expect(web(pictureOf(open(map, 2), at, [two()]), map).cards).toEqual({ ...old, 5: five });
    // This time 22 had a card of its own before the hub was unfolded.
    expect(web(pictureOf(open(map, 2), at, [two({ out: ["21"] })]), map).cards).toEqual({ ...old, 3: way.to, 5: five });
  });

  test("a card that has become a home stays", () => {
    const back = web(pictureOf(open(small(), 2), { 3: way.to }, [two()]), small([], { homes: [1, 3] }));
    expect(back.cards).toEqual({ ...old, 3: way.to });
  });

  test("an unknown system goes back as the system it turned out to be", () => {
    const known = small();
    const unknown = "unknown:1/ABC-123";
    const map = {
      ...known, systems: known.systems.filter((s) => s.id !== 3), connections: known.connections.filter((c) => c.b !== 3),
      unknowns: [{ system: 1, sig_id: "ABC-123" }],
    };
    const claimed = { ...known, connections: [...map.connections, link(1, 3, "ABC-123")] };
    const before = pictureOf(open(map, 2), { [unknown]: way.to }, [two({ madeWay: { [unknown]: way } })]);
    const [, found, back] = playedFrom(before, open(claimed, 2), claimed);
    expect(found.cards[3]).toEqual(way.to);
    expect(back.cards).toEqual(old);
  });

  test("a card that made way for two hubs goes back all the way once both are folded", () => {
    const further = { x: -300, y: 400 };
    const before = pictureOf(open(small(), 2, 9), { 3: further }, [two(), nine({ madeWay: { 3: { from: way.to, to: further } } })]);
    const [, one, both] = playedFrom(before, open(small(), 9), small());
    expect(one.cards[3]).toEqual(further);
    expect(both.cards).toEqual(old);
    const [, other, all] = playedFrom(before, open(small(), 2), small());
    expect(other.cards[3]).toEqual(way.to);
    expect(all.cards).toEqual(old);
  });

  test("an unfolded hub whose chain moves to its new connection folds in its new place (D11)", () => {
    const chain: [number, number][] = [[1, 2], [5, 6], [5, 51], [5, 52]];
    const mapWith = (more: [number, number][] = []) =>
      mapOf([1, 2, 5, 6, 51, 52], [...chain, ...more], { homes: [1], dead_ends: [{ hub: 5, systems: [51, 52] }] });
    const start: Picture = {
      ...web(null, mapWith()),
      cards: { 1: { x: 0, y: 0 }, 2: { x: 300, y: 0 }, 5: { x: 3000, y: 900 }, 6: { x: 2700, y: 900 }, "group:5": { x: 3300, y: 900 } },
    };
    const joined = mapWith([[2, 6]]);
    const [, fan, there, back] = playedFrom(start, open(mapWith(), 5), open(joined, 5), joined);
    const by = (p: Picture, id: string) => ({ x: p.cards[id].x - p.cards[5].x, y: p.cards[id].y - p.cards[5].y });
    expect(there.cards[5]).not.toEqual(fan.cards[5]);
    expect(moved(there, back)).toEqual([]);
    expect(by(back, "group:5")).toEqual(by(start, "group:5"));
    expect(broken(drawingOf(joined, back))).toEqual([]);
  });

  test("a folded card finds its place taken by another hub's fan until that is folded", () => {
    const before = pictureOf(open(small(), 2, 9), { 3: way.to, 92: old["group:2"] }, [two(), nine()]);
    const [, one, both] = playedFrom(before, open(small(), 9), small());
    expect(one.cards["group:2"]).not.toEqual(old["group:2"]);
    expect(broken(drawingOf(open(small(), 9), one))).toEqual([]);
    expect(both.cards).toEqual(old);
  });

  test("a folded card that made way for another hub goes back, even if unfolded since", () => {
    const moved = { from: old["group:9"], to: { x: 900, y: -600 } };
    const before = pictureOf(open(small(), 2, 9), {}, [
      two({ madeWay: { "group:9": moved } }), nine({ card: { x: 300, y: -200 } }),
    ]);
    expect(playedFrom(before, open(small(), 9), small())[2].cards).toEqual(old);
    expect(playedFrom(before, open(small(), 2), small()).map((p) => p.cards["group:9"])).toEqual([undefined, moved.to, moved.from]);
  });

  test("a card on the place of a hub's folded card, with two hubs unfolded at once, isn't covered by it", () => {
    const there = { from: way.from, to: old["group:9"] };
    const before = pictureOf(open(small(), 2, 9), { 3: there.to }, [two({ madeWay: { 3: there } }), nine({ turn: 1 })]);
    const [, one, both] = playedFrom(before, open(small(), 2), small());
    expect(broken(drawingOf(open(small(), 2), one))).toEqual([]);
    expect(both.cards).toEqual(old);
  });

  test("folding and unfolding one hub while the other is unfolded is no change", () => {
    // The old picture has a fault, so it only comes back if nothing has changed.
    const map = small([[2, 5]]);
    const before = pictureOf(open(map, 2, 9), { 3: way.to, 5: five }, [
      two(), nine({ madeWay: { 21: { from: { x: 900, y: -200 }, to: fan[21] } } }),
    ]);
    const pictures = playedFrom(before, open(map, 9), open(map, 9, 2), open(map, 2), map);
    expect(pictures[1].cards[3]).toEqual(way.to);
    expect(pictures.at(-1)!.cards).toEqual({ ...old, 5: five });
  });
});

describe("two hubs unfolded (D15)", () => {
  // Another hub right below the first one's ring, whose fan has to go through it.
  const others = [31, 32, 33, 34, 35, 36];
  const map = ring([[7, 9], ...others.map((e): [number, number] => [9, e])], {
    dead_ends: [{ hub: 2, systems: ends }, { hub: 9, systems: others }],
  });
  const both = { ...cards, 9: { x: 450, y: 320 }, "group:9": { x: 450, y: 440 } };
  const before: Picture = { ...web(null, map), cards: both };

  test.each([
    ["one after the other, folded in turn", [[2], [2, 9], [2], []]],
    ["one after the other, the first folded first", [[2], [2, 9], [9], []]],
    ["the other one first, and folded first", [[9], [2, 9], [2], []]],
    ["one after the other, folded at once", [[2], [2, 9], []]],
    ["at once, folded one by one", [[2, 9], [9], []]],
    ["at once, folded the other way round", [[2, 9], [2], []]],
    ["at once, and folded at once", [[2, 9], []]],
    ["the first unfolded again in between", [[2], [2, 9], [9], [9, 2], [2], []]],
  ])("%s: the old picture is back", (_, hubs) => {
    const maps = hubs.map((h) => open(map, ...h));
    const pictures = playedFrom(before, ...maps);
    expect(pictures.some((p) => moved(before, p).length > 0)).toBe(true);
    pictures.slice(1).forEach((picture, i) => {
      expect(broken(drawingOf(maps[i], picture))).toEqual([]);
      for (const id of [1, 2, 9]) expect(picture.cards[id]).toEqual(before.cards[id]);
    });
    expect(pictures.at(-1)!.cards).toEqual(both);
    expect(pictures.at(-1)!.unfolded).toEqual([]);
  });
});

describe("folded dead ends (D13, D16, D17)", () => {
  // Folded, the hub's line to its card crosses the one between 3 and 4.
  const map = (inside: number[], more: Partial<WebMap> = {}) =>
    mapOf([1, 2, 3, 4, 21, 22], [[1, 2], [1, 3], [3, 4], [2, 21], [2, 22]], {
      homes: [1], dead_ends: inside.length === 0 ? [] : [{ hub: 2, systems: inside }], ...more,
    });
  const places = {
    1: { x: 0, y: 0 }, 2: { x: 300, y: 0 }, 3: { x: 500, y: -250 }, 4: { x: 500, y: 250 }, "group:2": { x: 700, y: 0 },
  };
  const before: Picture = { ...web(null, map([21, 22])), cards: places };

  test("their card appearing moves nothing, whatever is wrong with the picture", () => {
    const alone = mapOf([1, 2, 3, 4], [[1, 2], [1, 3], [3, 4]], { homes: [1] });
    const start: Picture = { ...web(null, alone), cards: without(places, "group:2") };
    const after = web(start, map([21, 22]));
    expect(Object.keys(after.cards)).toHaveLength(5);
    expect(moved(start, after)).toEqual([]);
  });

  test("a character entering one and leaving it again moves nothing, and it goes back", () => {
    const [, inside, left] = playedFrom(before, map([22]), map([21, 22]));
    expect(Object.keys(inside.cards)).toContain("21");
    expect(moved(before, inside)).toEqual([]);
    expect(left.cards).toEqual(places);
  });

  test("nor does it if every dead end has a character in it", () => {
    const [, one, all, left] = playedFrom(before, map([22]), map([]), map([21, 22]));
    expect(all.cards).not.toHaveProperty("group:2");
    expect(moved(one, all)).toEqual([]);
    expect(left.cards).toEqual(places);
  });

  test("while the hub is unfolded, a dead end entered stays on folding, and goes back later", () => {
    const [, fan, inside, shut, left] =
      playedFrom(before, open(map([21, 22]), 2), open(map([22]), 2), map([22]), map([21, 22]));
    expect(inside.cards).toEqual(fan.cards);
    expect(shut.cards[21]).toEqual(fan.cards[21]);
    expect(broken(drawingOf(map([22]), shut))).toEqual([]);
    expect(moved(shut, left)).toEqual([]);
    expect(Object.keys(left.cards).sort()).toEqual(Object.keys(places).sort());
  });

  test("a connection EVE-Scout adds while the hub is unfolded is an ordinary new line", () => {
    const fan: Picture = {
      ...web(null, open(map([21, 22]), 2)),
      cards: { ...without(places, "group:2"), 21: { x: 700, y: 0 }, 22: { x: 300, y: 200 } },
    };
    const base = map([21, 22, 23]);
    const more = { ...base, systems: [...base.systems, { id: 23 }], connections: [...base.connections, link(2, 23)] };
    const after = web(fan, open(more, 2));
    const update = { was: open(map([21, 22]), 2), previous: fan, map: open(more, 2), picture: after, earlier: new Set<string>() };
    expect(brokenBy(update)).toEqual([]);
    // So cards may move to undo a crossing that was there already.
    expect(faults(open(map([21, 22]), 2), fan)).toBe(1);
    expect(faults(open(more, 2), after)).toBe(0);
    expect(after.cards[2]).toEqual(places[2]);
    // Folded, the same connection would have moved nothing.
    expect(moved(before, web(before, more))).toEqual([]);
  });
});
