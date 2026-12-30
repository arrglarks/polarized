import { describe, expect, test } from "vitest";
import real from "./testMaps/63-real";
import type { Point } from "./picture";
import { restored, textToSave } from "./savedPicture";
import saved from "./savedPicture.v1.json?raw";
import { play, type TestMap } from "./web/bench/model";
import { webMapOf } from "./web/bench/rules";
import { web, type Picture } from "./web/web";

/**
 * A file as the app has written it, of the test map 63-real with a hub
 * unfolded. It is never written anew: members have such files, and a change to
 * the format has to go on reading them or count them as none by their version.
 */
describe("a picture saved in the app's file format", () => {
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

const CONNECTION = { id: "c1", a: 1, b: 2 };
const HUB = {
  hub: 2, turn: 1, card: { x: 0, y: 90 }, out: ["3"], same: true,
  madeWay: { 1: { from: { x: 0, y: 0 }, to: { x: 10, y: 0 } } },
};
const PICTURE: Picture = {
  cards: { 1: { x: 10, y: 0 }, 2: { x: 300, y: -40 } },
  lines: [], placed: {}, tries: 7, tidiedUp: false, fromScratch: false,
  connections: [{ ...CONNECTION, first_seen: 1000 }],
  removed: { connections: ["c9"], cards: { 9: { x: 5, y: 5, connections: ["c9"] } } },
  unfolded: [HUB],
};

test("the cards' places, the connections and the unfolded hubs are saved, and what was removed is not (#688 D6, D30)", () => {
  expect(restored(textToSave(PICTURE))).toEqual({
    cards: PICTURE.cards, connections: [CONNECTION], unfolded: [HUB], removed: { connections: [], cards: {} },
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
    ["a newer version", with_({ version: 2 })],
    ["no cards", with_({ cards: undefined })],
    ["cards in a list", with_({ cards: [] })],
    ["a card without a place", with_({ cards: { 1: null } })],
    ["a place that is no number", with_({ cards: { 1: { x: "10", y: 0 } } })],
    // JSON has no Infinity, but reads this as it.
    ["a place out of this world", with_({}).replace('"x":300', '"x":1e999')],
    ["no connections", with_({ connections: undefined })],
    ["a connection without its other end", with_({ connections: [{ id: "c1", a: 1 }] })],
    ["no hubs", with_({ unfolded: undefined })],
    ["a hub without its card", with_({ unfolded: [{ ...HUB, card: undefined }] })],
    ["a hub with half a way", with_({ unfolded: [{ ...HUB, madeWay: { 1: { from: { x: 0, y: 0 } } } }] })],
    ["a hub whose dead ends have no ID", with_({ unfolded: [{ ...HUB, out: [3] }] })],
  ])("one with %s", (_, text) => {
    expect(restored(textToSave(PICTURE))).not.toBeNull();
    expect(restored(text)).toBeNull();
  });
});
