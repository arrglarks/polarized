import { describe, expect, test } from "vitest";
import { layout, type LayoutInput } from "./layout";
import { CARD, unknownKey, type Point } from "./picture";
import { SAVED_TREES } from "./web/bench/maps";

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

describe("top to bottom", () => {
  const down = (input: LayoutInput) => layout(input, "top-to-bottom");
  const left = (l: ReturnType<typeof layout>, ids: number[]) =>
    Math.min(...ids.map((id) => l.positions[id].x));
  const right = (l: ReturnType<typeof layout>, ids: number[]) =>
    Math.max(...ids.map((id) => l.positions[id].x + CARD.width));

  test("left to right is the layout with no direction given", () => {
    const input = map([H1], [H1, A, B, P], [[H1, A], [H1, B]]);
    expect(layout(input, "left-to-right")).toEqual(layout(input));
  });

  test("the home is on top and each step from it is a new row", () => {
    const l = down(map([H1], [H1, A, B], [[H1, A], [A, B]]));

    expect(l.positions[H1].y).toBeLessThan(l.positions[A].y);
    expect(l.positions[A].y).toBeLessThan(l.positions[B].y);
    expect(l.positions[A].x).toBe(l.positions[H1].x);
    expect(l.edges.map((e) => [e.source, e.target, e.crossLink])).toEqual([
      [H1, A, false],
      [A, B, false],
    ]);
  });

  test("siblings are side by side, unknown systems among them", () => {
    const l = down(map([H1], [H1, A, B], [[H1, A], [H1, B]], [[H1, "ABC-123"]]));

    const ghost = l.unknowns[unknownKey({ system: H1, sig_id: "ABC-123" })];
    expect(l.positions[A].y).toBe(l.positions[B].y);
    expect(ghost.y).toBe(l.positions[A].y);
    const xs = [l.positions[A].x, l.positions[B].x, ghost.x].sort((a, b) => a - b);
    expect(xs[1] - xs[0]).toBeGreaterThan(CARD.width);
    expect(xs[2] - xs[1]).toBeGreaterThan(CARD.width);
  });

  test("chains go side by side in home-list order, their homes level", () => {
    const l = down(
      map([H2, H1], [H1, H2, A, B, C, D], [[H1, A], [H1, B], [H2, C], [H2, D]]),
    );

    expect(right(l, [H2, C, D])).toBeLessThan(left(l, [H1, A, B]));
    expect(l.positions[H1].y).toBe(l.positions[H2].y);
  });

  test("systems no home reaches go right of the chains: small trees, then single ones", () => {
    const l = down(map([H1], [H1, A, B, P, C, D], [[H1, A], [A, B], [C, D]]));

    expect(left(l, [C, D])).toBeGreaterThan(right(l, [H1, A, B]));
    expect(l.positions[P].x).toBeGreaterThan(right(l, [C, D]));
    expect(l.positions[C].y).toBeLessThan(l.positions[D].y);
  });

  test("single pinned systems fill downwards, six to a column", () => {
    const pins = [1, 2, 3, 4, 5, 6, 7, 8].map((n) => P + n);
    const l = down(map([H1], [H1, ...pins], []));

    const at = pins.map((id) => l.positions[id]);
    expect(new Set(at.slice(0, 6).map((p) => p.x)).size).toBe(1);
    for (let i = 1; i < 6; i++) expect(at[i].y - at[i - 1].y).toBeGreaterThan(CARD.height);
    expect(at[6].x - at[0].x).toBeGreaterThan(CARD.width);
    expect(at[7].x).toBe(at[6].x);
    expect(at[6].y).toBe(at[0].y);
    expect(at[0].x).toBeGreaterThan(right(l, [H1]));
  });

  test("a cross-link's source is the end further up, or further left when level", () => {
    // A is B's child, a row below C.
    const up = down(map([H1], [H1, A, B, C], [[H1, B], [B, A], [H1, C], [A, C]]));
    expect(up.positions[C].y).toBeLessThan(up.positions[A].y);
    const link = up.edges.find((e) => e.id === `${A}:${C}`);
    expect([link?.source, link?.target, link?.crossLink]).toEqual([C, A, true]);

    // H2 is listed first, so it is further left though H1 has the lower ID.
    const level = down(map([H2, H1], [H1, H2], [[H1, H2]]));
    expect(level.edges.map((e) => [e.source, e.target, e.crossLink])).toEqual([[H2, H1, true]]);
  });

  test("no two cards overlap, and the input order never matters", () => {
    const input = map(
      [H2, H1],
      [H1, H2, A, B, C, D, P, P + 1, P + 2, P + 3],
      [[H1, A], [A, B], [H1, B], [H2, C], [C, D, true], [D, A], [P, P + 1]],
      [[A, "ABC-123"], [A, "DEF-456"], [P + 2, "GHI-789"], [H2, "JKL-012"]],
    );
    const l = down(input);
    for (let seed = 1; seed <= 20; seed++) expect(down(shuffled(input, seed))).toEqual(l);

    const cards = [...Object.values(l.positions), ...Object.values(l.unknowns)];
    expect(cards).toHaveLength(14);
    for (const [i, p] of cards.entries()) {
      for (const q of cards.slice(i + 1)) {
        const apart =
          Math.abs(p.x - q.x) >= CARD.width || Math.abs(p.y - q.y) >= CARD.height;
        expect(apart, `${JSON.stringify(p)} and ${JSON.stringify(q)}`).toBe(true);
      }
    }
  });
});

/** `input` with `pins` pinned. */
const pinned = (input: LayoutInput, pins: number[]): LayoutInput => ({
  ...input,
  systems: input.systems.map((s) => ({ ...s, pinned: pins.includes(s.id) })),
});

describe.each(["left-to-right", "top-to-bottom"] as const)("the order of chains, %s (#745 D43)", (direction) => {
  /** `groups` in the order the tree puts them, each apart from the next. */
  function inOrder(input: LayoutInput, groups: Record<string, number[]>): string[] {
    const { positions } = layout(input, direction);
    const down = direction === "top-to-bottom";
    const spans = Object.entries(groups).map(([name, ids]) => {
      const starts = ids.map((id) => (down ? positions[id].x : positions[id].y));
      return { name, from: Math.min(...starts), to: Math.max(...starts) + (down ? CARD.width : CARD.height) };
    }).sort((p, q) => p.from - q.from);
    for (const [i, { name, from }] of spans.entries()) {
      if (i > 0) expect(from, `${name} after ${spans[i - 1].name}`).toBeGreaterThan(spans[i - 1].to);
    }
    return spans.map(({ name }) => name);
  }

  test("homes' chains, chains with a pin, single pinned systems, other chains, other single ones", () => {
    // The later a group comes, the lower its IDs.
    const input = map([91, 81], [91, 92, 81, 82, 71, 72, 61, 62, 51, 52, 41, 42], [[91, 92], [81, 82], [71, 72], [51, 52]]);

    expect(inOrder(pinned(input, [72, 61, 62]), {
      "other single ones": [41, 42],
      "other chain": [51, 52],
      "single pinned systems": [61, 62],
      "chain with a pin": [71, 72],
      "second home": [81, 82],
      "first home": [91, 92],
    })).toEqual([
      "first home", "second home", "chain with a pin", "single pinned systems", "other chain", "other single ones",
    ]);
  });

  test("chains go by their lowest system ID, whichever system is pinned", () => {
    const input = map([], [11, 18, 12, 17, 21, 28, 22, 27], [[18, 11], [17, 12], [28, 21], [27, 22]]);

    // The chain with the lowest ID has the pin with the highest.
    expect(inOrder(pinned(input, [18, 12]), {
      "other, 22": [22, 27], "other, 21": [21, 28], "pinned, 12": [12, 17], "pinned, 11": [11, 18],
    })).toEqual(["pinned, 11", "pinned, 12", "other, 21", "other, 22"]);
  });

  test("a chain's folded dead ends count for the order, and it doesn't grow from their card", () => {
    // Hub 21 has the dead ends 1 and 22, hub 31 has 41. -21 and -31 are their
    // cards, as `treePicture` passes them.
    const chains = pinned(map([], [11, 18, 21, 31], [[11, 18], [21, -21], [31, -31]]), [11, 21, 31]);
    const folded = { ...chains, systems: [...chains.systems, { id: -21, folded: [22, 1] }, { id: -31, folded: [41] }] };
    const order = ["with 1", "with 11", "with 31"];

    expect(inOrder(folded, { "with 31": [31, -31], "with 11": [11, 18], "with 1": [21, -21] })).toEqual(order);
    expect(layout(folded, direction).edges.map((e) => [e.source, e.target]))
      .toEqual(expect.arrayContaining([[21, -21], [31, -31]]));

    // A character in 1 takes it out of its group. No chain changes places.
    const visited = {
      ...folded,
      systems: [...chains.systems, { id: 1 }, { id: -21, folded: [22] }, { id: -31, folded: [41] }],
      connections: [...folded.connections, { id: "1:21", a: 1, b: 21, collapsed: false }],
    };
    expect(inOrder(visited, { "with 31": [31, -31], "with 11": [11, 18], "with 1": [1, 21, -21] })).toEqual(order);
  });

  test("single systems go by their IDs", () => {
    const { positions } = layout(pinned(map([], [15, 11, 14, 12, 13, 16], []), [13, 11, 15]), direction);
    const along = (id: number) => (direction === "top-to-bottom" ? positions[id].y : positions[id].x);

    for (const ids of [[11, 13, 15], [12, 14, 16]]) {
      expect(along(ids[0])).toBeLessThan(along(ids[1]));
      expect(along(ids[1])).toBeLessThan(along(ids[2]));
    }
  });

  test("a chain or single system without a home or pin moves no other", () => {
    // Pinned are a chain, a system with an unknown one, and more single systems than fit in a row.
    const singles = [61, 62, 63, 64, 65, 66, 67];
    const pins = [72, 75, ...singles];
    const links: [number, number][] = [[91, 92], [81, 82], [71, 72]];
    const before = pinned(map([91, 81], [91, 92, 81, 82, 71, 72, 75, ...singles], links, [[75, "ABC-123"]]), pins);
    // Their IDs are before, between and after those of the rest.
    const comes: [systems: number[], links: [number, number][], unknowns: [number, string][]][] = [
      [[1, 2, 3], [[1, 2], [2, 3]], []],
      [[73, 99], [[73, 99]], []],
      [[4], [], [[4, "DEF-456"]]],
      [[5, 74, 98], [], []],
    ];
    const was = layout(before, direction);

    for (const [systems, more, unknowns] of comes) {
      const extra = map([], systems, more, unknowns);
      const now = layout({
        homes: before.homes,
        systems: [...extra.systems, ...before.systems],
        connections: [...extra.connections, ...before.connections],
        unknowns: [...extra.unknowns, ...before.unknowns],
      }, direction);
      expect(now.positions).toMatchObject(was.positions);
      expect(now.unknowns).toMatchObject(was.unknowns);
      expect(Object.keys(now.positions)).toHaveLength(before.systems.length + systems.length);
    }
  });

  test("the same systems, pins and connections give the same tree, whatever the input order", () => {
    const input = pinned(
      map([91, 81], [91, 92, 81, 71, 72, 73, 61, 62, 51, 52, 41, 42],
        [[91, 92], [71, 72], [72, 73], [73, 71], [51, 52]], [[62, "ABC-123"], [51, "DEF-456"]]),
      [73, 61, 62],
    );
    for (let seed = 1; seed <= 20; seed++) {
      expect(layout(shuffled(input, seed), direction)).toEqual(layout(input, direction));
    }
  });
});

/** What the test maps have little or nothing of. The first home has the higher ID. */
const ODDS_AND_ENDS = map(
  [H2, H1, A, P + 99],
  // -B is the card with hub B's folded dead ends, as `treePicture` passes it.
  [H1, H2, A, B, C, D, -B, P, P + 1, P + 2, P + 3, P + 4, ...[10, 11, 12, 13, 14, 15, 16, 17].map((n) => P + n)],
  [
    // Two homes next to each other, a third in the middle of a chain, and a
    // system both of the first two reach.
    [H1, H2], [H1, A], [A, B], [H1, C], [H2, C], [C, D, true], [B, -B],
    // A chain without a home, with a loop and a second connection.
    [P, P + 1], [P + 1, P + 2], [P, P + 2], [P + 2, P + 3], [P + 3, P + 2],
    // P + 99 is a home that is not shown.
    [D, P + 99],
  ],
  // P + 4 has only unknown systems.
  [[P + 4, "ABC-123"], [P + 4, "DEF-456"], [H2, "GHI-789"], [P + 3, "JKL-012"], [P + 99, "MNO-345"]],
);

/** Where every card of `input` is in both tree directions, a line per card. */
function savedText(name: string, input: LayoutInput): string {
  const across = layout(input, "left-to-right");
  const down = layout(input, "top-to-bottom");
  const at = (p: Point) => `${p.x},${p.y}`;
  const line = (key: string, p: Point, q: Point) => `${key}  ${at(p)}  ${at(q)}`;
  return [
    `# ${name}`,
    ...Object.keys(across.positions).map(Number).sort((p, q) => p - q)
      .map((id) => line(String(id), across.positions[id], down.positions[id])),
    ...Object.keys(across.unknowns).sort()
      .map((key) => line(key, across.unknowns[key], down.unknowns[key])),
  ].join("\n");
}

const SAVED_HEADER = `\
Where the tree puts every card (layout.test.ts, #651): its system ID, or system/signature for an
unknown system, then x,y left to right, then x,y top to bottom.

CHANGING THESE POSITIONS REARRANGES EVERY MEMBER'S MAP, and members on different versions of the
app see different maps. So it has to be on purpose. If this test fails after a dependency update or
a change that wasn't meant to move cards, undo that instead of saving the new positions.

Only if every map should be rearranged: npx vitest run src/lib/layout.test.ts -u`;

// The maps' `steps` are for the web: the tree doesn't depend on what the map was before.
test("the tree puts every card where it always has, in both tree directions", async () => {
  expect(SAVED_TREES).toHaveLength(8);
  const saved = [
    SAVED_HEADER,
    ...SAVED_TREES.map(({ name, start }) =>
      savedText(name, { ...start, systems: start.systems.map((id) => ({ id })) }),
    ),
    savedText("odds and ends", ODDS_AND_ENDS),
  ];
  await expect(`${saved.join("\n\n")}\n`).toMatchFileSnapshot("./treePositions.txt");
});
