import { describe, expect, test } from "vitest";
import real from "./testMaps/63-real";
import type { Point } from "./picture";
import { restored, textToSave } from "./savedPicture";
import saved from "./savedPicture.v1.json?raw";
import savedNow from "./savedPicture.v2.json?raw";
import { chainsOf } from "./web/cards";
import { mapOf } from "./web/bench/handMade";
import { play, type TestMap } from "./web/bench/model";
import { webMapOf } from "./web/bench/rules";
import { web, type Picture, type WebMap } from "./web/web";

/**
 * A file as the app wrote it in version 1 of the format, of the test map 63-real
 * with a hub unfolded. It is never written anew: members have such files, and a change to
 * the format has to go on reading them or count them as none by their version.
 */
describe("a picture saved in the file format of version 1", () => {
  const testMap = real as TestMap;
  const unfolding = testMap.steps.findIndex((s) => s.changes.some((c) => c.do === "unfold"));
  const map = webMapOf(play(testMap)[unfolding + 1]);
  const file = JSON.parse(saved) as {
    cards: Record<string, Point>;
    unfolded: { hub: number; card: Point; madeWay: Record<string, { from: Point; to: Point }> }[];
  };

  test("no card moves when it is loaded", () => {
    expect(Object.keys(file.cards).length).toBeGreaterThan(60);
    expect(web(restored(saved), map, { away: true }).cards).toEqual(file.cards);
  });

  test("a hub that was unfolded is folded by the restart: what made way goes back, and no other card moves", () => {
    const folded = web(restored(saved), { ...map, unfolded: [] }, { away: true });
    const [{ hub, card, madeWay }] = file.unfolded;
    const at = file.cards[hub];
    expect(Object.keys(madeWay).length).toBeGreaterThan(0);
    const { [`group:${hub}`]: group, ...others } = folded.cards;
    expect(group).toEqual({ x: at.x + card.x, y: at.y + card.y });
    expect(Object.keys(others).length).toBeGreaterThan(40);
    for (const [id, place] of Object.entries(others)) {
      expect(place, id).toEqual(madeWay[id]?.from ?? file.cards[id]);
    }
  });
});

/**
 * The same for version 2: the test map before that hub is unfolded, with all
 * chains hidden but the first. It is never written anew either.
 */
test("no card moves when a picture of version 2 is loaded, and the chains hidden in it are back where they were", () => {
  const testMap = real as TestMap;
  const at = testMap.steps.findIndex((s) => s.changes.some((c) => c.do === "unfold"));
  const played = webMapOf(play(testMap)[at]);
  const map: WebMap = { ...played, connections: played.connections.map((c, i) => ({ ...c, first_seen: 1_700_000_000_000 + i })) };
  const first = new Set(chainsOf(map)[0].cards);
  const shows = (id: number) => first.has(String(id));
  const shown: WebMap = {
    ...map,
    systems: map.systems.filter((s) => shows(s.id)),
    connections: map.connections.filter((c) => shows(c.a) || shows(c.b)),
    unknowns: map.unknowns.filter((u) => shows(u.system)),
    dead_ends: map.dead_ends.filter((d) => shows(d.hub)),
  };
  const { cards, gone } = JSON.parse(savedNow) as { cards: Record<string, Point>; gone: Record<string, Point> };
  expect(Object.keys(cards).length).toBeGreaterThan(20);
  expect(Object.keys(gone).length).toBeGreaterThan(10);
  const start = web(restored(savedNow), shown, { away: true });
  expect(start.cards).toEqual(cards);
  // One more has gone, which isn't on the map any more.
  const back = web(start, map).cards;
  expect(Object.keys(back)).toHaveLength(Object.keys(cards).length + Object.keys(gone).length - 1);
  for (const [id, place] of Object.entries(back)) expect(place, id).toEqual(cards[id] ?? { x: gone[id].x, y: gone[id].y });
});

const CONNECTION = { id: "c1", a: 1, b: 2 };
const HUB = {
  hub: 2, turn: 1, card: { x: 0, y: 90 }, out: ["3"], same: true,
  madeWay: { 1: { from: { x: 0, y: 0 }, to: { x: 10, y: 0 } } },
};
const PICTURE: Picture = {
  cards: { 1: { x: 10, y: 0 }, 2: { x: 300, y: -40 } },
  lines: [], placed: {}, tries: 7, tidiedUp: false, fromScratch: false,
  connections: [{ ...CONNECTION, first_seen: 1000 }],
  removed: { connections: ["c8", "c9 900"], cards: { 9: { x: 5, y: 5, connections: ["c9 900"], went: 3 } } },
  unfolded: [HUB],
};

test("the cards' places, the connections and the unfolded hubs are saved, and where the cards were that have gone (#688 D30, #745 D44)", () => {
  expect(restored(textToSave(PICTURE))).toEqual({
    cards: PICTURE.cards,
    connections: PICTURE.connections,
    unfolded: [HUB],
    // Of the connections only those that a card left with: c8 went by itself.
    removed: { connections: ["c9 900"], cards: PICTURE.removed.cards },
  });
});

test("of the cards that have gone, only the 1,000 that went last are saved (#745 D44)", () => {
  // The lower a system's ID the later it went, so that no order but that counts.
  const gone = (n: number) => Object.fromEntries(Array.from({ length: n }, (_, i) =>
    [i + 100, { x: i, y: 0, connections: [`c${i}`], went: n - i }]));
  const savedOf = (n: number) => restored(textToSave({ ...PICTURE, removed: { connections: [], cards: gone(n) } }))!.removed;
  expect(Object.keys(savedOf(1000).cards)).toHaveLength(1000);
  const { cards, connections } = savedOf(1002);
  expect(Object.keys(cards)).toHaveLength(1000);
  expect(Object.keys(cards)).toEqual(expect.arrayContaining(["100", "1099"]));
  expect(cards).not.toHaveProperty("1100");
  expect(cards).not.toHaveProperty("1101");
  expect(connections).toHaveLength(1000);
  expect(connections).not.toContain("c1000");
});

describe("a chain that comes back after a restart (#745 D44, D45)", () => {
  /** Systems in a row, from `a` to `b`. */
  const row = (a: number, b: number) => Array.from({ length: b - a + 1 }, (_, i) => a + i);
  const linksOf = (ids: number[]) => ids.slice(1).map((id, i): [number, number] => [ids[i], id]);
  /** A map of `chains`, each in a row but for a loop at its start. */
  const mapWith = (...chains: number[][]): WebMap => {
    const map = mapOf(chains.flat(), chains.flatMap((ids) => [...linksOf(ids), [ids[0], ids[3]] as [number, number]]), { homes: [1] });
    return { ...map, connections: map.connections.map((c) => ({ ...c, first_seen: 1000 })) };
  };
  const [home, large] = [row(1, 5), row(11, 40)];
  const both = mapWith(home, large);
  // The chain without a home stands where a first drawing wouldn't have it.
  const drawn = web(null, both);
  const places = Object.fromEntries(Object.entries(drawn.cards).map(([id, { x, y }]) =>
    [id, Number(id) > 10 ? { x: x + 700, y: y + 400 } : { x: x - 300, y: y - 50 }]));
  const before: Picture = { ...drawn, cards: places };
  /** The picture of `map` when the app starts with the last one of `last`. */
  const restart = (last: Picture, map: WebMap) => web(restored(textToSave(last)), map, { away: true });

  test("is back in its old place, and what was showing stays", () => {
    const hidden = web(before, mapWith(home));
    const start = restart(hidden, mapWith(home));
    expect(start.cards).toEqual(hidden.cards);
    expect(web(start, both).cards).toEqual(places);
    // Restarted once more in between, too.
    expect(web(restart(start, mapWith(home)), both).cards).toEqual(places);
  });

  test("is so if it was still showing when the app was closed", () => {
    expect(web(restart(before, mapWith(home)), both).cards).toEqual(places);
  });

  test("is so if most of the map shows again at once, as the app starts", () => {
    const start = restart(web(before, mapWith(home)), both);
    expect(start.cards).toEqual(places);
    expect(start.fromScratch).toBe(false);
  });

  test("is so if nothing at all showed meanwhile", () => {
    const empty = restart(before, mapOf([]));
    expect(empty.cards).toEqual({});
    expect(web(empty, both).cards).toEqual(places);
    expect(restart(empty, both).cards).toEqual(places);
  });

  test("went before what goes after the restart, whatever their systems' IDs", () => {
    const third = row(51, 54);
    const all = web(before, mapWith(home, large, third));
    const start = restart(web(all, mapWith(home, third)), mapWith(home, third));
    const { cards } = web(start, mapWith(home)).removed;
    expect(cards[51].went).toBeGreaterThan(cards[11].went);
    const other = restart(web(all, mapWith(home, large)), mapWith(home, large));
    const { cards: turned } = web(other, mapWith(home)).removed;
    expect(turned[11].went).toBeGreaterThan(turned[51].went);
  });

  test("goes elsewhere if its connections are other holes by now", () => {
    const hidden = web(before, mapWith(home));
    const later = { ...both, connections: both.connections.map((c) => (c.a > 10 ? { ...c, first_seen: 2000 } : c)) };
    const start = restart(hidden, later);
    for (const id of home) expect(start.cards[id]).toEqual(places[id]);
    expect(start.cards[11]).not.toEqual(places[11]);
  });

  test("is placed as new if it was hidden during a tidy up", () => {
    const tidy = web(web(before, mapWith(home)), mapWith(home), { tidyUp: true });
    expect(tidy.tidiedUp).toBe(true);
    const back = web(restart(tidy, mapWith(home)), both);
    for (const id of home) expect(back.cards[id]).toEqual(tidy.cards[id]);
    for (const id of large) expect(back.cards[id]).not.toEqual(places[id]);
  });
});

describe("counts as none (#688 D31)", () => {
  const with_ = (more: object) => JSON.stringify({ ...JSON.parse(textToSave(PICTURE)), ...more });

  test("no file", () => expect(restored(null)).toBeNull());

  test.each([
    ["nothing in it", ""],
    ["cut short", textToSave(PICTURE).slice(0, -20)],
    ["no object", "null"],
    ["a list", "[]"],
    ["no version", with_({ version: undefined })],
    ["a newer version", with_({ version: 3 })],
    ["no cards", with_({ cards: undefined })],
    ["cards in a list", with_({ cards: [] })],
    ["a card without a place", with_({ cards: { 1: null } })],
    ["a place that is no number", with_({ cards: { 1: { x: "10", y: 0 } } })],
    // JSON has no Infinity, but reads this as it.
    ["a place out of this world", with_({}).replace('"x":300', '"x":1e999')],
    ["no connections", with_({ connections: undefined })],
    ["a connection without its other end", with_({ connections: [{ id: "c1", a: 1 }] })],
    ["a connection first seen at no time", with_({ connections: [{ ...CONNECTION, first_seen: "1000" }] })],
    ["nothing about what has gone", with_({ gone: undefined })],
    ["a card that has gone without a place", with_({ gone: { 9: { connections: ["c9"], went: 1 } } })],
    ["a card that has gone without its connections", with_({ gone: { 9: { x: 5, y: 5, went: 1 } } })],
    ["a card that went at no time", with_({ gone: { 9: { x: 5, y: 5, connections: ["c9"] } } })],
    ["no hubs", with_({ unfolded: undefined })],
    ["a hub without its card", with_({ unfolded: [{ ...HUB, card: undefined }] })],
    ["a hub with half a way", with_({ unfolded: [{ ...HUB, madeWay: { 1: { from: { x: 0, y: 0 } } } }] })],
    ["a hub whose dead ends have no ID", with_({ unfolded: [{ ...HUB, out: [3] }] })],
  ])("one with %s", (_, text) => {
    expect(restored(textToSave(PICTURE))).not.toBeNull();
    expect(restored(text)).toBeNull();
  });
});
