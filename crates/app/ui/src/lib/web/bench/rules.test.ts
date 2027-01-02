import { describe, expect, test } from "vitest";
import { chainsOf } from "../cards";
import { drawLines } from "../lines";
import { web, type Picture, type WebMap } from "../web";
import { PARTS } from "./checkPart";
import { mapOf } from "./handMade";
import { broken, brokenBy, brokenByTidyUp } from "./rules";
import type { Card, Line } from "./score";

describe("the rule checker, on one picture", () => {
  const card = (id: string, x: number, y: number): Card => ({ id, x, y, width: 168, height: 64 });
  const line = (source: string, target: string): Line => ({ id: `${source}-${target}`, source, target, points: [] });

  test("cards may touch but not overlap", () => {
    const lines = [line("1", "2")];
    expect(broken({ cards: [card("1", 0, 0), card("2", 168, 0)], lines, labels: [], signatures: [] })).toEqual([]);
    expect(broken({ cards: [card("1", 0, 0), card("2", 167, 63)], lines, labels: [], signatures: [] })).toHaveLength(1);
  });

  test("cards of different chains keep 90 px, measured straight between them", () => {
    const at = (x: number, y: number) =>
      broken({ cards: [card("1", 0, 0), card("2", 0, 100), card("3", x, y)], lines: [line("1", "2")], labels: [], signatures: [] });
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
    ({ cards: places, lines: [], partsKey: "", placed, tries: 0, connections: [], gone: { connections: [], cards: {} }, unfolded: [], tidiedUp: false, fromScratch: false });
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

test("every part of the maps has its own test file, so that none is left out", () => {
  const files = import.meta.glob<string>("./parts/*.test.ts", { query: "?raw", import: "default", eager: true });
  const checked = Object.values(files).flatMap((text) => [...text.matchAll(/^checkPart\((\d+)\);/gm)].map((m) => Number(m[1])));
  expect(checked.sort((p, q) => p - q)).toEqual(Array.from({ length: PARTS }, (_, i) => i + 1));
});
