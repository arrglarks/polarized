import { describe, expect, test } from "vitest";
import { move, score, type Card, type Drawing, type Line } from "./score";

const card = (id: string, x: number, y: number): Card => ({ id, x, y, width: 100, height: 40 });
const line = (source: string, target: string, ...points: [number, number][]): Line => ({
  id: `${source}-${target}`, source, target, points: points.map(([x, y]) => ({ x, y })),
});
const drawing = (cards: Card[], lines: Line[] = []): Drawing => ({ cards, lines, labels: [] });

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

  test("overlapping cards, length and area", () => {
    const s = score(drawing([card("a", 0, 0), card("b", 50, 20), card("c", 100, 0)], [line("a", "c", [0, 0], [30, 40])]));
    expect([s.overlaps, s.length]).toEqual([2, 50]);
    expect(s.area).toBeCloseTo((200 * 60) / 1e6);
  });
});

describe("move", () => {
  test("the view follows one card, so a shift of the whole map moves nothing on screen", () => {
    const after = drawing(corners.map((c) => ({ ...c, id: { a: "1", b: "2", c: "3", d: "4" }[c.id]!, x: c.x + 70 })));
    const before = drawing(after.cards.map((c) => ({ ...c, x: c.x - 70 })));
    expect(move(before, after, 1, [1])).toMatchObject({ stayed: 1, distance: 0, swapped: 0, homes: 1 });
  });

  test("one card swapping places with another", () => {
    const before = drawing([card("1", 0, 0), card("2", 200, 0), card("3", 400, 0)]);
    const after = drawing([card("1", 0, 0), card("2", 400, 0), card("3", 200, 0), card("4", 600, 0)]);
    const m = move(before, after, 1, [1]);
    expect(m).toMatchObject({ cards: 3, homes: 0 });
    expect(m.stayed).toBeCloseTo(1 / 3);
    expect(m.far).toBeCloseTo(2 / 3);
    expect(m.swapped).toBeCloseTo(1 / 3);
  });
});
