import { describe, expect, test } from "vitest";
import { CARD, layout, unknownKey, type LayoutInput } from "./layout";

const H1 = 31000001;
const H2 = 31000002;
const A = 31000010;
const B = 31000011;
const C = 31000012;
const D = 31000013;
const P = 30000142;

function map(
  homes: number[],
  systems: number[],
  links: [number, number, boolean?][],
  unknowns: [number, string][] = [],
): LayoutInput {
  return {
    homes,
    unknowns: unknowns.map(([system, sig_id]) => ({ system, sig_id })),
    systems: systems.map((id) => ({ id })),
    connections: links.map(([a, b, collapsed]) => ({
      id: `${Math.min(a, b)}:${Math.max(a, b)}`,
      a,
      b,
      collapsed: collapsed ?? false,
    })),
  };
}

/** A copy with systems and connections in a shuffled order and ends swapped. */
function shuffled(input: LayoutInput, seed: number): LayoutInput {
  let s = seed;
  const rand = () => ((s = (s * 1103515245 + 12345) % 2 ** 31) / 2 ** 31);
  const shuffle = <T>(xs: T[]) =>
    xs
      .map((x) => [rand(), x] as const)
      .sort((p, q) => p[0] - q[0])
      .map(([, x]) => x);
  return {
    homes: input.homes,
    systems: shuffle(input.systems),
    connections: shuffle(input.connections).map((c) =>
      rand() < 0.5 ? { ...c, a: c.b, b: c.a } : c,
    ),
    unknowns: shuffle(input.unknowns),
  };
}

const bottom = (l: ReturnType<typeof layout>, ids: number[]) =>
  Math.max(...ids.map((id) => l.positions[id].y));
const top = (l: ReturnType<typeof layout>, ids: number[]) =>
  Math.min(...ids.map((id) => l.positions[id].y));

describe("layout", () => {
  test("a chain grows left to right from its home", () => {
    const l = layout(map([H1], [H1, A, B], [[H1, A], [A, B]]));

    expect(l.positions[H1].x).toBeLessThan(l.positions[A].x);
    expect(l.positions[A].x).toBeLessThan(l.positions[B].x);
    expect(l.edges.map((e) => [e.source, e.target, e.crossLink])).toEqual([
      [H1, A, false],
      [A, B, false],
    ]);
  });

  test("a connection that closes a loop is a cross-link and doesn't move systems", () => {
    const tree = layout(map([H1], [H1, A, B], [[H1, A], [H1, B]]));
    const loop = layout(map([H1], [H1, A, B], [[H1, A], [H1, B], [A, B]]));

    expect(loop.positions).toEqual(tree.positions);
    const cross = loop.edges.filter((e) => e.crossLink).map((e) => e.id);
    expect(cross).toEqual([`${A}:${B}`]);
  });

  test("the first route by system ID wins in a loop", () => {
    // H1 reaches C through A (lower ID) and through B; A's route is the tree.
    const l = layout(map([H1], [H1, A, B, C], [[H1, B], [H1, A], [B, C], [A, C]]));

    const treeIntoC = l.edges.find((e) => e.target === C && !e.crossLink);
    expect(treeIntoC?.source).toBe(A);
    expect(l.edges.find((e) => e.id === `${B}:${C}`)?.crossLink).toBe(true);
  });

  test("two homes give two chains stacked in home-list order", () => {
    // H2 is listed first, so its chain is on top even though H1 < H2.
    const l = layout(
      map([H2, H1], [H1, H2, A, B, C, D], [[H1, A], [A, B], [H2, C], [C, D]]),
    );

    expect(bottom(l, [H2, C, D])).toBeLessThan(top(l, [H1, A, B]));
    expect(l.positions[H1].x).toBe(l.positions[H2].x);
  });

  test("a system reached from two homes belongs to the first home's chain", () => {
    const l = layout(map([H1, H2], [H1, H2, A], [[H1, A], [H2, A]]));

    expect(l.edges.find((e) => e.id === `${H1}:${A}`)?.crossLink).toBe(false);
    expect(l.edges.find((e) => e.id === `${H2}:${A}`)?.crossLink).toBe(true);
    expect(l.positions[H2].y).toBeGreaterThan(l.positions[A].y);
  });

  test("pinned systems not connected to a home go in a group below the chains", () => {
    const l = layout(map([H1], [H1, A, B, P, C, D], [[H1, A], [A, B], [C, D]]));

    const chain = [H1, A, B];
    expect(top(l, [P, C, D])).toBeGreaterThan(bottom(l, chain));
    // C-D is laid out as its own little tree.
    expect(l.positions[C].x).toBeLessThan(l.positions[D].x);
    expect(l.edges.find((e) => e.id === `${C}:${D}`)?.crossLink).toBe(false);
  });

  test("collapsed connections still count for layout and say so", () => {
    const open = layout(map([H1], [H1, A, B], [[H1, A], [A, B]]));
    const collapsed = layout(map([H1], [H1, A, B], [[H1, A, true], [A, B]]));

    expect(collapsed.positions).toEqual(open.positions);
    expect(collapsed.edges.find((e) => e.id === `${H1}:${A}`)?.collapsed).toBe(true);
  });

  test("the same map always gives the same layout, whatever the input order", () => {
    const input = map(
      [H2, H1],
      [H1, H2, A, B, C, D, P],
      [[H1, A], [A, B], [H1, B], [H2, C], [C, D, true], [D, A]],
      [[A, "ABC-123"], [A, "DEF-456"], [P, "GHI-789"], [H2, "JKL-012"]],
    );
    const expected = layout(input);

    for (let seed = 1; seed <= 20; seed++) {
      expect(layout(shuffled(input, seed))).toEqual(expected);
    }
  });

  test("an empty map has no positions", () => {
    expect(layout(map([], [], []))).toEqual({ positions: {}, unknowns: {}, edges: [] });
  });
});

describe("unknown systems in the layout", () => {
  const at = (l: ReturnType<typeof layout>, system: number, sig_id: string) =>
    l.unknowns[unknownKey({ system, sig_id })];

  test("an unknown system is a leaf child of its system, a column to its right", () => {
    const l = layout(map([H1], [H1, A, B], [[H1, A], [A, B]], [[A, "ABC-123"]]));

    const ghost = at(l, A, "ABC-123");
    // In the same column as A's real child B, not overlapping it.
    expect(ghost.x).toBe(l.positions[B].x);
    expect(Math.abs(ghost.y - l.positions[B].y)).toBeGreaterThanOrEqual(CARD.height);
    // It takes no part in connections.
    expect(l.edges.map((e) => e.id)).toEqual([`${H1}:${A}`, `${A}:${B}`]);
  });

  test("several unknown systems of one system don't overlap", () => {
    const l = layout(map([H1], [H1], [], [[H1, "ABC-123"], [H1, "DEF-456"]]));

    const [p, q] = [at(l, H1, "ABC-123"), at(l, H1, "DEF-456")];
    expect(p.x).toBe(q.x);
    expect(p.x).toBeGreaterThan(l.positions[H1].x);
    expect(Math.abs(p.y - q.y)).toBeGreaterThanOrEqual(CARD.height);
  });

  test("a pinned system with an unknown system is a small tree below the chains", () => {
    const l = layout(map([H1], [H1, A, P], [[H1, A]], [[P, "ABC-123"]]));

    const ghost = at(l, P, "ABC-123");
    expect(ghost.x).toBeGreaterThan(l.positions[P].x);
    expect(ghost.y).toBe(l.positions[P].y);
    expect(l.positions[P].y).toBeGreaterThan(bottom(l, [H1, A]));
  });
});
