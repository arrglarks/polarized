import { beforeAll, describe, expect, test } from "vitest";
import { web, type Picture } from "../web";
import { RANDOM_MAPS, SLOW, TEST_MAPS } from "./maps";
import { broken, drawingOf, inAnotherOrder, webMapOf } from "./rules";
import type { Card, Line } from "./score";

describe("the rule checker", () => {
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

const MAPS = [...TEST_MAPS, ...RANDOM_MAPS].map((m, i) => ({ name: `${i + 1}: ${m.name}`, map: webMapOf(m.start) }));

describe.each(MAPS)("a first drawing of map $name", { timeout: SLOW }, ({ map }) => {
  let picture: Picture;
  beforeAll(() => {
    picture = web(null, map);
  }, SLOW);

  test("keeps R7 and D8", () => {
    expect(broken(drawingOf(map, picture))).toEqual([]);
  });

  test("comes out the same whatever order the map is listed in (R5)", () => {
    expect(web(null, inAnotherOrder(map))).toEqual(picture);
  });

  test("takes at most 250,000 tries (D3)", () => {
    expect(picture.tries).toBeGreaterThan(0);
    expect(picture.tries).toBeLessThanOrEqual(250_000);
  });
});
