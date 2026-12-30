import { beforeAll, describe, expect, test } from "vitest";
import { unknownCardId } from "../../picture";
import { chainsOf } from "../cards";
import { drawLines } from "../lines";
import { web, type Picture, type WebMap } from "../web";
import { mapOf } from "./handMade";
import { labelWidthsOf } from "./labels";
import { RANDOM_MAPS, SLOW, TEST_MAPS } from "./maps";
import { beginningOf, play } from "./model";
import { broken, brokenBy, brokenByTidyUp, drawingOf, drawnOf, inAnotherOrder, movedBy, webMapOf } from "./rules";
import { distanceTo, score, type Card, type Line } from "./score";
import { withTidyUp } from "./tidyUps";

describe("the rule checker, on one picture", () => {
  const card = (id: string, x: number, y: number): Card => ({ id, x, y, width: 168, height: 64 });
  const line = (source: string, target: string): Line => ({ id: `${source}-${target}`, source, target, points: [] });

  test("cards may touch but not overlap", () => {
    const lines = [line("1", "2")];
    expect(broken({ cards: [card("1", 0, 0), card("2", 168, 0)], lines, labels: [] })).toEqual([]);
    expect(broken({ cards: [card("1", 0, 0), card("2", 167, 63)], lines, labels: [] })).toHaveLength(1);
  });

  test("cards of different chains keep 90 px, measured straight between them", () => {
    const at = (x: number, y: number) =>
      broken({ cards: [card("1", 0, 0), card("2", 0, 100), card("3", x, y)], lines: [line("1", "2")], labels: [] });
    expect(at(0, 254)).toEqual([]);
    expect(at(0, 253)).toHaveLength(1);
    // 72 px beside and 54 px below: 90 px corner to corner.
    expect(at(240, 218)).toEqual([]);
    expect(at(239, 218)).toHaveLength(1);
  });
});

describe("the rule checker, on an update", () => {
  /** Home 1 with 2 beside it, and 3 and 4 above and below the line between those. */
  const cards = { 1: { x: 0, y: 0 }, 2: { x: 600, y: 0 }, 3: { x: 300, y: -200 }, 4: { x: 300, y: 200 } };
  const was = mapOf([1, 2, 3, 4], [[1, 2], [2, 3], [2, 4]], { homes: [1] });
  const connected = mapOf([1, 2, 3, 4], [[1, 2], [2, 3], [2, 4], [3, 4]], { homes: [1] });
  const pictureOf = (places: Picture["cards"], placed: Picture["cards"] = {}): Picture =>
    ({ cards: places, lines: [], placed, tries: 0, connections: [], removed: { connections: [], cards: {} }, unfolded: [], tidiedUp: false, fromScratch: false });
  const check = (map: WebMap, places: Picture["cards"], placed: Picture["cards"] = {}, earlier: string[] = []) =>
    brokenBy({ was, previous: pictureOf(cards), map, picture: pictureOf(places, placed), earlier: new Set(earlier) })
      .map((what) => what.slice(0, 2));
  const undone = { ...cards, 4: { x: 700, y: -200 } };

  test("nothing moved breaks nothing, nor does a card that undoes a crossing", () => {
    expect(check(connected, cards)).toEqual([]);
    expect(check(connected, undone)).toEqual([]);
    expect(check(connected, { ...cards, 4: { x: 301, y: 200 } })).toEqual([]);
  });

  test("a home that moves breaks R1", () => {
    expect(check(connected, { ...undone, 1: { x: 2, y: 0 } })).toEqual(["R1"]);
  });

  test("a card that moves without a new line breaks R2, and so it does if the line is back", () => {
    expect(check(was, undone)).toEqual(["R2", "R3", "R4"]);
    expect(check(connected, undone, {}, ["3-4"])).toEqual(["R2"]);
  });

  test("a card that moves though nothing crossed breaks R3, wherever the new cards ended up", () => {
    const more = mapOf([1, 2, 3, 4, 5], [[1, 2], [2, 3], [2, 4], [2, 5]], { homes: [1] });
    const five = { x: 900, y: 0 };
    expect(check(more, { ...cards, 5: five }, { 5: five })).toEqual([]);
    expect(check(more, { ...undone, 5: five }, { 5: five })).toEqual(["R3", "R4"]);
  });

  test("a card that moves without undoing a fault breaks R4", () => {
    expect(check(connected, { ...cards, 4: { x: 300, y: 300 } })).toEqual(["R4"]);
  });

  test("a chain without a home may move to its new connection, and isn't counted (D11)", () => {
    const loose = mapOf([1, 2, 5, 6], [[1, 2], [5, 6]], { homes: [1] });
    const far = { 1: { x: 0, y: 0 }, 2: { x: 300, y: 0 }, 5: { x: 0, y: 900 }, 6: { x: 300, y: 900 } };
    const near = { 5: { x: 600, y: 0 }, 6: { x: 900, y: 0 } };
    const check = (homes: number[], placed: Picture["cards"], earlier: string[] = []) => brokenBy({
      was: { ...loose, homes }, previous: pictureOf(far), earlier: new Set(earlier),
      map: mapOf([1, 2, 5, 6], [[1, 2], [5, 6], [2, 5]], { homes }), picture: pictureOf({ ...far, ...near }, placed),
    }).map((what) => what.slice(0, 2));
    expect(check([1], near)).toEqual([]);
    // Not if it has a home, if the picture doesn't say that it moved as a chain, or if the line is back.
    expect(check([1, 5], near)).toEqual(["R1", "R3", "R4"]);
    expect(check([1], {})).toEqual(["R3", "R4"]);
    expect(check([1], near, ["2-5"])).toEqual(["R2", "R3", "R4"]);
  });

  test("a tidy up may move anything, but not leave more faults, nor move a thing if it found nothing better (D47)", () => {
    const [before, after] = [cards, undone].map((places) => web(pictureOf(places), connected));
    const check = (previous: Picture, picture: Picture, tidiedUp: boolean) =>
      brokenByTidyUp({ previous, map: connected, picture: { ...picture, tidiedUp } }).map((what) => what.slice(0, 3));
    // The web undoes the crossing by itself, so this is only drawn like that.
    const crossed = { ...before, cards, lines: drawLines(chainsOf(connected), cards) };
    expect(check(crossed, after, true)).toEqual([]);
    expect(check(after, crossed, true)).toEqual(["D47"]);
    expect(check(after, after, true)).toEqual(["D47"]);
    expect(check(after, after, false)).toEqual([]);
    expect(check(crossed, after, false)).toEqual(["D47"]);
  });

  test("a new single system goes below the chains (D12)", () => {
    const more = mapOf([1, 2, 3, 4, 5, 6], [[1, 2], [2, 3], [2, 4]], { homes: [1, 6] });
    const home = { x: 0, y: 1000 };
    const at = (y: number, homes = [1, 6]) =>
      check({ ...more, homes }, { ...cards, 5: { x: 900, y }, 6: home }, { 5: { x: 900, y }, 6: home });
    expect(at(1064)).toEqual([]);
    // A home without a connection is among the chains.
    expect(at(1063)).toEqual(["D1"]);
    expect(at(0)).toEqual(["D1"]);
    // Both are single systems then, and only 5 is beside a chain.
    expect(at(0, [1])).toEqual(["D1"]);
    expect(at(264, [1])).toEqual([]);
    // One that was there stays wherever it is.
    expect(brokenBy({
      was: more, previous: pictureOf({ ...cards, 5: { x: 900, y: 0 }, 6: home }), map: more,
      picture: pictureOf({ ...cards, 5: { x: 900, y: 0 }, 6: home }), earlier: new Set(),
    })).toEqual([]);
  });

  test("D8 is for the cards an update placed or moved", () => {
    const split = mapOf([1, 2, 3, 4], [[1, 2], [2, 3]], { homes: [1] });
    const near = { ...cards, 4: { x: 600, y: 80 } };
    const update = { was, previous: pictureOf(near), map: split, picture: pictureOf(near), earlier: new Set<string>() };
    expect(brokenBy(update)).toEqual([]);
    expect(brokenBy({ ...update, previous: pictureOf(cards) }).map((what) => what.slice(0, 2))).toContain("D8");
  });
});

const MAPS = [...TEST_MAPS, ...RANDOM_MAPS].map(withTidyUp).map((m, i) => ({ ...m, name: `${i + 1}: ${m.name}` }));

describe.each(MAPS)("map $name", { timeout: SLOW }, (testMap) => {
  const maps = play(testMap).map(webMapOf);
  const names = ["the first drawing", ...testMap.steps.map((s) => s.name)];
  /** Which map and picture each step went on from: the ones before it, or before the tidy up that it undoes. */
  const from = [0, ...testMap.steps.map(({ undoTidyUp = 1 }, i) => i + 1 - undoTidyUp)];
  /** The picture of `map`, which is that of step `i`, after the pictures `soFar`. */
  const next = (soFar: readonly Picture[], map: WebMap, i: number) => web(soFar.at(-1) ?? null, map, {
    labelWidths: labelWidthsOf(map),
    tidyUp: testMap.steps[i - 1]?.tidyUp,
    ...(from[i] < i - 1 && { undoTidyUp: soFar[from[i]] }),
  });
  const pictures: Picture[] = [];
  beforeAll(() => {
    maps.forEach((map, i) => pictures.push(next(pictures, map, i)));
  }, SLOW);

  test("the first drawing keeps R7 and D8", () => {
    expect(broken(drawingOf(maps[0], pictures[0]))).toEqual([]);
  });

  test("every update keeps R1 to R4, R7 and D8", () => {
    const found = testMap.steps.flatMap(({ sameAs, tidyUp }, k) => {
      const [i, was] = [k + 1, from[k + 1]];
      const update = { was: maps[was], previous: pictures[was], map: maps[i], picture: pictures[i] };
      if (tidyUp) return brokenByTidyUp(update).map((what) => `${names[i]}: ${what}`);
      const earlier = new Set(maps.slice(0, was + 1).flatMap((map) => map.connections.map((c) => c.id)));
      return brokenBy({ ...update, earlier, isBack: sameAs !== undefined }).map((what) => `${names[i]}: ${what}`);
    });
    expect(found).toEqual([]);
  });

  test("hubs stay folded or unfolded in a tidy up, and no place from before is remembered (D46, D48)", () => {
    const i = testMap.steps.findIndex((s) => s.tidyUp) + 1;
    expect(i).toBeGreaterThan(0);
    const cards = (p: Picture) => Object.keys(p.cards).sort();
    expect(cards(pictures[i])).toEqual(cards(pictures[i - 1]));
    if (pictures[i].tidiedUp) expect(pictures[i]).toMatchObject({ removed: { cards: {} }, unfolded: [] });
  });

  test("no line as drawn passes behind a card, nor runs on top of another (D18, D19)", () => {
    const found = maps.flatMap((map, i) => {
      const { behind, hidden } = score(drawnOf(map, pictures[i]));
      return behind + hidden === 0 ? [] : [`${names[i]}: ${behind} behind cards, ${hidden} hidden`];
    });
    expect(found).toEqual([]);
  });

  test("the labels of connections between the same two systems are each on their own line (D19)", () => {
    const found = maps.flatMap((map, i) => {
      const { lines } = drawnOf(map, pictures[i]);
      const spots = new Map(pictures[i].lines.map((l) => [l.id, l.label]));
      const twins = lines.filter((l) => lines.some((o) => o !== l && o.source === l.source && o.target === l.target));
      return twins.filter((l) => distanceTo(spots.get(l.id)!, l.points) > 0.5).map((l) => `${names[i]}: ${l.id}`);
    });
    expect(found).toEqual([]);
  });

  test("every picture comes out the same whatever order the map is listed in (R5)", () => {
    const others: Picture[] = [];
    maps.forEach((map, i) => {
      others.push(next(others, inAnotherOrder(map), i));
      expect(others[i], names[i]).toEqual(pictures[i]);
    });
  });

  test("takes at most 250,000 tries for a first drawing or a tidy up, and 150,000 for an update (D3)", () => {
    expect(pictures[0].tries).toBeGreaterThan(0);
    expect(pictures[0].tries).toBeLessThanOrEqual(250_000);
    testMap.steps.forEach(({ tidyUp }, i) =>
      expect(pictures[i + 1].tries, names[i + 1]).toBeLessThanOrEqual(tidyUp ? 250_000 : 150_000));
  });

  test("the whole map arriving at once on its first few systems keeps the rules while it is shown", () => {
    const was = webMapOf(beginningOf(testMap.start, 4));
    const previous = web(null, was);
    const picture = web(previous, maps[0]);
    expect(brokenBy({ was, previous, map: maps[0], picture, earlier: new Set() })).toEqual([]);
    expect(web(previous, inAnotherOrder(maps[0]))).toEqual(picture);
    expect(picture.tries).toBeLessThanOrEqual(150_000);
  });

  test("the leftmost system cut off from its chain is no row for the next single system (D9, D12)", () => {
    // As far left as every chain that is drawn from scratch.
    const { cards } = pictures[0];
    const [left] = maps[0].systems.map((s) => String(s.id)).filter((id) => id in cards && !maps[0].homes.includes(Number(id)))
      .sort((p, q) => cards[p].x - cards[q].x);
    const previous: Picture = {
      ...pictures[0],
      cards: Object.fromEntries(Object.entries(cards).map(([id, p]) => [id, { x: p.x - cards[left].x, y: p.y }])),
    };
    const isLeft = (id: number) => String(id) === left;
    const cut: WebMap = {
      ...maps[0],
      connections: maps[0].connections.filter((c) => !isLeft(c.a) && !isLeft(c.b)),
      unknowns: maps[0].unknowns.filter((u) => !isLeft(u.system)),
      dead_ends: maps[0].dead_ends.filter((d) => !isLeft(d.hub)),
    };
    const alone = web(previous, cut);
    expect(alone.cards[left]).toEqual(previous.cards[left]);
    const map = { ...cut, systems: [...cut.systems, { id: 99_999 }] };
    const picture = web(alone, map);
    expect(picture.cards).toHaveProperty("99999");
    expect(brokenBy({ was: cut, previous: alone, map, picture, earlier: new Set() })).toEqual([]);
  });

  test("an undone removal, a hub folded again and a character leaving a dead end bring the old picture back (D6, D15, D16)", () => {
    const back = testMap.steps.flatMap(({ name, sameAs }, i) => (sameAs === undefined ? [] : [{ name, at: i + 1, sameAs }]));
    expect(back).not.toEqual([]);
    for (const { name, at, sameAs } of back) expect(pictures[at].cards, name).toEqual(pictures[at - sameAs].cards);
  });

  test("a card that folding a hub moves goes back to where it was before (D15)", () => {
    maps.forEach((map, i) => {
      if (!maps[from[i]].unfolded.some((hub) => !map.unfolded.includes(hub))) return;
      for (const id of movedBy({ previous: pictures[from[i]], picture: pictures[i] }).moved) {
        // Or its unknown system was, if it was one (D4).
        const was = map.connections.filter((c) => String(c.b) === id && c.a_wormhole.sig_id !== null)
          .map((c) => unknownCardId({ system: c.a, sig_id: c.a_wormhole.sig_id! }));
        const places = pictures.slice(0, from[i]).flatMap((p) => [id, ...was].map((card) => p.cards[card]));
        expect(places, `${names[i]}: ${id}`).toContainEqual(pictures[i].cards[id]);
      }
    });
  });
});
