import { describe, expect, test } from "vitest";
import { score, type Card, type Drawing, type Line } from "./score";

const card = (id: string, x: number, y: number): Card => ({ id, x, y, width: 100, height: 40 });
const line = (source: string, target: string, ...points: [number, number][]): Line => ({
  id: `${source}-${target}`, source, target, points: points.map(([x, y]) => ({ x, y })),
});
const drawing = (cards: Card[], lines: Line[] = []): Drawing => ({ cards, lines, labels: [], signatures: [] });

// Four cards at the corners of a 400×200 box.
const corners = [card("a", 0, 0), card("b", 400, 0), card("c", 0, 200), card("d", 400, 200)];

describe("score", () => {
  test("two lines that cross count once, also at a bend", () => {
    const straight = line("a", "d", [100, 20], [400, 220]);
    expect(score(drawing(corners, [straight, line("c", "b", [100, 220], [400, 20])])).crossings).toBe(1);
    const bent = line("c", "b", [100, 220], [250, 120], [400, 20]);
    expect(score(drawing(corners, [straight, bent])).crossings).toBe(1);
  });

  test("lines that only leave the same card don't cross, but can cross further on", () => {
    const one = line("a", "b", [100, 20], [400, 20]);
    expect(score(drawing(corners, [one, line("a", "d", [100, 20], [400, 220])])).crossings).toBe(0);
    const back = line("a", "d", [100, 20], [200, -50], [300, 100], [400, 220]);
    expect(score(drawing(corners, [one, back])).crossings).toBe(1);
  });

  test("a line behind a card counts once, and not for its own ends", () => {
    const cards = [...corners, card("e", 200, 90)];
    expect(score(drawing(cards, [line("a", "d", [100, 20], [400, 220])])).behind).toBe(1);
    expect(score(drawing(cards, [line("a", "b", [100, 20], [400, 20])])).behind).toBe(0);
  });

  test("a line on top of another is hidden, not crossed; one beside it is neither", () => {
    const one = line("a", "b", [100, 20], [400, 20]);
    const on = score(drawing(corners, [one, { ...one, id: "again" }]));
    expect([on.hidden, on.crossings]).toEqual([1, 0]);
    const beside = score(drawing(corners, [one, line("a", "b", [100, 30], [400, 30])]));
    expect([beside.hidden, beside.crossings]).toEqual([0, 0]);
  });

  test("a signature counts once, whatever it covers or is covered by, and a label not for a signature", () => {
    const at = (line: string, left: number, top: number) => ({ line, box: [left, top, left + 25, top + 12] as const });
    const scored = (labels: Drawing["labels"], signatures: Drawing["signatures"]) => {
      const s = score({ ...drawing(corners), labels, signatures });
      return [s.labels, s.signatures];
    };
    // Clear of card a, which ends at 100, and of each other.
    expect(scored([at("a-b", 130, 10)], [at("a-b", 100, 10), at("a-b", 375, 10)])).toEqual([0, 0]);
    // On card a; on a label; on each other.
    expect(scored([], [at("a-b", 90, 10)])).toEqual([0, 1]);
    expect(scored([at("a-b", 120, 10)], [at("a-b", 100, 10)])).toEqual([0, 1]);
    expect(scored([], [at("a-b", 100, 10), at("a-c", 110, 15)])).toEqual([0, 2]);
  });

  test("the length of the lines", () => {
    const bent = line("a", "c", [0, 0], [30, 40], [30, 50]);
    expect(score(drawing(corners, [bent, line("a", "b", [100, 20], [400, 20])])).length).toBe(360);
  });
});
