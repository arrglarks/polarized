import { describe, expect, test } from "vitest";
import { CARD, type Position } from "../layout";
import { web, type WebMap } from "./web";

/** A map of `systems` with `links` between them; anything else as given. */
function map(systems: number[], links: [number, number][] = [], more: Partial<WebMap> = {}): WebMap {
  return {
    homes: [],
    systems: systems.map((id) => ({ id })),
    connections: links.map(([a, b], i) => ({ id: `c${i}`, a, b })),
    unknowns: [],
    dead_ends: [],
    unfolded: [],
    ...more,
  };
}

/** The box around `ids`: left, top, right, bottom. */
function around(cards: Record<string, Position>, ids: (string | number)[]): [number, number, number, number] {
  const at = ids.map((id) => cards[id]);
  return [
    Math.min(...at.map((p) => p.x)),
    Math.min(...at.map((p) => p.y)),
    Math.max(...at.map((p) => p.x)) + CARD.width,
    Math.max(...at.map((p) => p.y)) + CARD.height,
  ];
}

/** Checks that the groups of cards lie top to bottom in this order, 90 px or more apart. */
function expectStacked(cards: Record<string, Position>, groups: (string | number)[][]): void {
  expect(Object.keys(cards).sort()).toEqual(groups.flat().map(String).sort());
  const boxes = groups.map((ids) => around(cards, ids));
  boxes.slice(1).forEach((box, i) => {
    expect(box[1] - boxes[i][3], `${groups[i]} above ${groups[i + 1]}`).toBeGreaterThanOrEqual(90);
  });
}

describe("chains drawn from scratch (D7)", () => {
  test("those with a home come first, in the order of the home list", () => {
    const { cards } = web(null, map([1, 2, 3, 4, 5, 6, 7], [[1, 2], [3, 4], [5, 6], [6, 7]], { homes: [4, 1] }));
    expectStacked(cards, [[3, 4], [1, 2], [5, 6, 7]]);
  });

  test("two homes in one chain count as the first of them", () => {
    const { cards } = web(null, map([1, 2, 3, 4, 5], [[1, 2], [3, 4], [4, 5]], { homes: [3, 1, 5] }));
    expectStacked(cards, [[3, 4, 5], [1, 2]]);
  });

  test("then the others, largest first and then by lowest system ID", () => {
    const { cards } = web(null, map(
      [5, 9, 10, 100, 11, 12, 13, 14, 15],
      [[100, 9], [10, 11], [12, 13], [13, 14], [15, 5]],
    ));
    expectStacked(cards, [[12, 13, 14], [5, 15], [9, 100], [10, 11]]);
  });

  test("single systems come last, those with only unknown systems being small chains", () => {
    const unknowns = [{ system: 2, sig_id: "ABC-123" }, { system: 2, sig_id: "DEF-456" }];
    const { cards } = web(null, map([1, 2, 3, 4, 5], [[4, 5]], { unknowns }));
    expectStacked(cards, [[2, "unknown:2/ABC-123", "unknown:2/DEF-456"], [4, 5], [1, 3]]);
  });

  test("a home without a connection is among the chains, with room for a card on every side (D12)", () => {
    const { cards } = web(null, map([1, 2, 3, 4, 5, 6], [[1, 2], [4, 5]], { homes: [1, 3, 4] }));
    expectStacked(cards, [[1, 2], [3], [4, 5], [6]]);
    const [, above] = around(cards, [3]);
    expect(above - around(cards, [1, 2])[3]).toBeGreaterThanOrEqual(90 + CARD.height + 90);
    expect(around(cards, [4, 5])[1] - (above + CARD.height)).toBeGreaterThanOrEqual(90 + CARD.height + 90);
  });

  test("a hub's dead ends are one card while folded, and cards of their own while unfolded", () => {
    const dead_ends = [{ hub: 2, systems: [7, 8, 9] }];
    const links: [number, number][] = [[1, 2], [2, 7], [2, 8], [2, 9]];
    const more = { homes: [1], dead_ends, unknowns: [{ system: 8, sig_id: "ABC-123" }] };
    const folded = web(null, map([1, 2, 7, 8, 9], links, more));
    expect(Object.keys(folded.cards).sort()).toEqual(["1", "2", "group:2"]);
    const unfolded = web(null, map([1, 2, 7, 8, 9], links, { ...more, unfolded: [2] }));
    expect(Object.keys(unfolded.cards).sort()).toEqual(["1", "2", "7", "8", "9", "unknown:8/ABC-123"]);
  });

  test("what a map lists of systems it doesn't show is left out", () => {
    const { cards } = web(null, map([1, 2], [[1, 2], [2, 3], [2, 2]], {
      homes: [4, 1],
      unknowns: [{ system: 3, sig_id: "ABC-123" }],
      dead_ends: [{ hub: 3, systems: [5] }],
    }));
    expect(Object.keys(cards).sort()).toEqual(["1", "2"]);
  });

  test("an empty map gives an empty picture", () => {
    expect(web(null, map([]))).toEqual({ cards: {}, tries: 0 });
  });
});

describe("single systems (D12)", () => {
  test("they go in rows of six by system ID, whatever order they are listed in", () => {
    const { cards } = web(null, map([12, 3, 7, 1, 100, 25, 8, 9]));
    const rows = new Map<number, string[]>();
    for (const [id, p] of Object.entries(cards)) rows.set(p.y, [...(rows.get(p.y) ?? []), id]);
    const ordered = [...rows].sort(([p], [q]) => p - q)
      .map(([, ids]) => ids.sort((p, q) => cards[p].x - cards[q].x));
    expect(ordered).toEqual([["1", "3", "7", "8", "9", "12"], ["25", "100"]]);
    expect(cards[25].x).toBe(cards[1].x);
  });

  test("a pinned one is like any other: the web isn't told of pins", () => {
    const { cards } = web(null, map([1, 2, 3, 4], [[1, 2]], { homes: [1] }));
    expectStacked(cards, [[1, 2], [3, 4]]);
    expect(cards[3].y).toBe(cards[4].y);
  });
});

describe("the code that places cards", () => {
  const sources = import.meta.glob("./*.ts", { query: "?raw", import: "default", eager: true }) as Record<string, string>;
  const code = Object.entries(sources).filter(([file]) => !file.endsWith(".test.ts"));

  test("uses nothing that may differ between engines or runs (D2)", () => {
    expect(code.map(([file]) => file)).toContain("./web.ts");
    // These are exact, or rounded the same way everywhere by the standard.
    const same = ["abs", "ceil", "floor", "imul", "max", "min", "round", "sign", "sqrt", "trunc"];
    for (const [file, text] of code) {
      const bare = text.replace(/\/\*[^]*?\*\/|\/\/.*/g, "");
      for (const [, name] of bare.matchAll(/\bMath\b\W*(\w*)/g)) expect(same, `${file} uses Math.${name}`).toContain(name);
      expect(bare, file).not.toMatch(/\*\*|\b(Date|performance|crypto|Intl|localeCompare|toLocale\w*)\b/);
    }
  });

  test("loads neither Svelte Flow nor anything else that wants a window (D27)", () => {
    for (const [file, text] of code) {
      for (const [, from] of text.matchAll(/\bfrom\s+"([^"]+)"/g)) {
        expect(from, file).toMatch(/^\.\/|^\.\.\/layout$/);
      }
    }
  });
});
