import { afterEach, describe, expect, test, vi } from "vitest";
import { LABEL_BOX } from "./labelSpot";
import { CARD, svgPath, type PictureLine, type Point, type ShownMap } from "./picture";
import { treePicture } from "./tree";

const [HOME, NEXT, A, B, C, D, E, HOME2] = [709, 7, 1, 2, 3, 4, 5, 6];

/** A map with `homes`, `ids` and a connection per pair of `links`, with the ID `a:b`. */
function map(homes: number[], ids: number[], links: [number, number][], extra: Partial<ShownMap> = {}): ShownMap {
  return {
    homes,
    systems: ids.map((id) => ({ id })),
    connections: links.map(([a, b]) => ({ id: `${a}:${b}`, a, b, collapsed: false })),
    unknowns: [],
    groups: [],
    ...extra,
  };
}

const byId = (lines: readonly PictureLine[]) => Object.fromEntries(lines.map((l) => [l.id, l]));

describe("without a window", () => {
  afterEach(() => {
    vi.doUnmock("@xyflow/svelte");
    vi.resetModules();
  });

  // The web is worked out in a web worker (#688 D27).
  test("the code the layouts share loads in plain Node, without Svelte Flow", async () => {
    expect(typeof window).toBe("undefined");
    vi.resetModules();
    vi.doMock("@xyflow/svelte", () => {
      throw new Error("Svelte Flow was loaded");
    });
    const { treePicture } = await import("./tree");
    const { svgPath } = await import("./picture");

    const { lines } = treePicture(map([HOME], [HOME, NEXT], [[HOME, NEXT]]), "left-to-right");
    expect(svgPath(lines[0].route)).toBe("M169,32 C243,32 243,32 317,32");
  });
});

describe("the tree's picture", () => {
  test("has a card for every system, unknown system and folded group, by its card's ID", () => {
    const { cards } = treePicture(
      map([HOME], [HOME, NEXT], [[HOME, NEXT]], {
        unknowns: [{ system: HOME, sig_id: "ABC-123" }],
        groups: [{ hub: NEXT }],
      }),
      "left-to-right",
    );

    expect([...cards.keys()].sort()).toEqual(["7", "709", "group:7", "unknown:709/ABC-123"]);
    expect(cards.get("group:7")!.x).toBeGreaterThan(cards.get("7")!.x + CARD.width);
  });

  test("a group whose hub isn't shown has neither card nor line", () => {
    const { cards, lines } = treePicture(map([HOME], [HOME], [], { groups: [{ hub: NEXT }] }), "left-to-right");

    expect([...cards.keys()]).toEqual(["709"]);
    expect(lines).toEqual([]);
  });

  test("a line outside the tree is dashed, the tree's own are not", () => {
    const { lines } = treePicture(
      map([HOME], [HOME, A, B], [[HOME, A], [HOME, B], [A, B]], { unknowns: [{ system: A, sig_id: "ABC-123" }] }),
      "left-to-right",
    );

    expect(lines.filter((l) => l.dashed).map((l) => l.id)).toEqual([`${A}:${B}`]);
  });

  test("the line to a folded group has no label", () => {
    const { lines } = treePicture(
      map([HOME], [HOME, NEXT], [[HOME, NEXT]], { groups: [{ hub: NEXT }] }),
      "left-to-right",
    );

    expect(byId(lines)[`group:${NEXT}`].label).toBeNull();
    expect(byId(lines)[`${HOME}:${NEXT}`].label).not.toBeNull();
  });

  test.each([
    ["left-to-right", { x: CARD.width + 1, y: CARD.height / 2 }, { x: -1, y: CARD.height / 2 }],
    ["top-to-bottom", { x: CARD.width / 2, y: CARD.height + 1 }, { x: CARD.width / 2, y: -1 }],
  ] as const)("%s, a line leaves by the far side of a card and arrives at the near side", (direction, out, into) => {
    const { cards, lines } = treePicture(map([HOME], [HOME, NEXT], [[HOME, NEXT]]), direction);
    const off = (p: Point, card: string) => ({ x: p.x - cards.get(card)!.x, y: p.y - cards.get(card)!.y });
    const [{ route, source, target }] = lines;

    expect([source, target]).toEqual([String(HOME), String(NEXT)]);
    expect(off(route.from, source)).toEqual(out);
    expect(off(route.curves.at(-1)!.to, target)).toEqual(into);
  });
});

describe("label ends (#255)", () => {
  // HOME — NEXT, and NEXT a hub out to A, B and C.
  const hubLinks: [number, number][] = [[HOME, NEXT], [NEXT, A], [NEXT, B], [NEXT, C]];
  const hubMap = map([HOME], [HOME, NEXT, A, B, C], hubLinks);
  /** The end of its line each label is at, or `null` for the middle. */
  const labelEnds = (m: ShownMap) =>
    Object.fromEntries(
      treePicture(m, "left-to-right").lines.map((l) => {
        const [across] = l.label!.shift;
        return [l.id, across > 0 ? "source" : across < 0 ? "target" : null];
      }),
    );

  test("a connection's label goes to the end with fewer lines", () => {
    const ends = labelEnds(hubMap);
    // Every spoke leads away from the hub, to its own system's end.
    expect(ends[`${NEXT}:${A}`]).toBe("target");
    expect(ends[`${NEXT}:${B}`]).toBe("target");
    expect(ends[`${NEXT}:${C}`]).toBe("target");
    // HOME has one line, NEXT four.
    expect(ends[`${HOME}:${NEXT}`]).toBe("source");
  });

  test("with the same number of lines at both ends the label stays in the middle", () => {
    expect(labelEnds(map([HOME], [HOME, NEXT], [[HOME, NEXT]]))[`${HOME}:${NEXT}`]).toBeNull();
  });

  test("a line to an unknown system follows the same rule, the unknown system having one line", () => {
    const ghost = { system: NEXT, sig_id: "ABC-123" };
    const toGhost = `unknown:${NEXT}/ABC-123`;
    // NEXT, a hub, has the unknown system's line as its fifth.
    expect(labelEnds({ ...hubMap, unknowns: [ghost] })[toGhost]).toBe("target");
    // And it counts at NEXT: HOME — NEXT is no longer a tie.
    const lone = map([HOME], [HOME, NEXT], [[HOME, NEXT]]);
    expect(labelEnds({ ...lone, unknowns: [ghost] })[`${HOME}:${NEXT}`]).toBe("source");
    // A system whose only line is to its unknown system: a tie.
    const alone = { ...lone, connections: [], unknowns: [{ ...ghost, system: HOME }] };
    expect(labelEnds(alone)[`unknown:${HOME}/ABC-123`]).toBeNull();
  });

  test("labels that would share one side of a card stay in their lines' middles", () => {
    // HOME has two lines, each to a hub with more: both labels would sit
    // at HOME's right, on top of each other.
    const twoHubs = map([HOME], [HOME, NEXT, A, B, C, D], [...hubLinks, [HOME, B], [B, D]]);
    const ends = labelEnds(twoHubs);
    expect(ends[`${HOME}:${NEXT}`]).toBeNull();
    expect(ends[`${HOME}:${B}`]).toBeNull();
    // A label alone on its side of a card still goes there.
    expect(ends[`${NEXT}:${A}`]).toBe("target");
  });
});

describe("labels top to bottom", () => {
  type Box = { what: string; left: number; right: number; top: number; bottom: number };

  /** Every label, as wide as a label gets, that is over a card or another label. */
  function overlaps(m: ShownMap): string[] {
    const { cards, lines } = treePicture(m, "top-to-bottom");
    const labels = lines.map(({ id, label }): Box => {
      const x = label!.x + (label!.shift[0] / 100) * LABEL_BOX.width;
      const y = label!.y + (label!.shift[1] / 100) * LABEL_BOX.height;
      return {
        what: `label of ${id}`,
        left: x - LABEL_BOX.width / 2,
        right: x + LABEL_BOX.width / 2,
        top: y - LABEL_BOX.height / 2,
        bottom: y + LABEL_BOX.height / 2,
      };
    });
    const boxes = [...cards].map(
      ([what, { x, y }]): Box => ({ what, left: x, right: x + CARD.width, top: y, bottom: y + CARD.height }),
    );
    const found: string[] = [];
    for (const [i, p] of labels.entries()) {
      for (const q of [...boxes, ...labels.slice(i + 1)]) {
        if (p.left < q.right && q.left < p.right && p.top < q.bottom && q.top < p.bottom) {
          found.push(`${p.what} over ${q.what}`);
        }
      }
    }
    return found;
  }

  test("a hub's fan has its labels side by side, clear of the cards", () => {
    const fan = [...Array(12).keys()].map((i) => 100 + i);
    expect(overlaps(map([HOME], [HOME, ...fan], fan.map((id) => [HOME, id])))).toEqual([]);
    // Each card has as many lines as its hub, or more.
    const even = map([HOME], [HOME, A, B, C, D], [[HOME, A], [HOME, B], [A, C], [B, D]]);
    expect(overlaps(even)).toEqual([]);
  });

  test("a cross-link's label is clear of the cards it passes and of other labels", () => {
    // Every system joined to every other.
    const all = [HOME, A, B, C];
    const pairs = all.flatMap((a, i) => all.slice(i + 1).map((b): [number, number] => [a, b]));
    expect(overlaps(map([HOME], all, pairs))).toEqual([]);
    // Down two rows, past the card between.
    const past = map(
      [HOME],
      [HOME, A, B, C, D, E],
      [[HOME, A], [A, B], [B, C], [HOME, D], [D, E], [D, C], [A, E]],
    );
    expect(overlaps(past)).toEqual([]);
    // Between two chains, their homes included.
    const chains = map(
      [HOME, HOME2],
      [HOME, HOME2, A, B, C, D],
      [[HOME, A], [HOME, B], [HOME2, C], [HOME2, D], [HOME, HOME2], [A, D], [HOME2, B]],
    );
    expect(overlaps(chains)).toEqual([]);
  });

  test("two connections between the same systems have a label each", () => {
    const twice = map([HOME], [HOME, A], [[HOME, A]]);
    twice.connections.push({ id: "second", a: HOME, b: A, collapsed: false });
    expect(overlaps(twice)).toEqual([]);
  });
});

// The eight test maps of #688, as they start, as in `layout.test.ts`.
const TEST_MAPS = Object.values(
  import.meta.glob("./testMaps/*.ts", { import: "default", eager: true }) as Record<
    string,
    { name: string; start: Pick<ShownMap, "homes" | "connections" | "unknowns"> & { systems: number[] } }
  >,
);

/** What the test maps have little or nothing of. */
const ODDS_AND_ENDS = map(
  [HOME2, HOME, A],
  [HOME, HOME2, NEXT, A, B, C, D, E, 100, 101, 102],
  [
    // Homes next to each other, a system two of them reach, and a loop.
    [HOME, HOME2], [HOME, A], [A, NEXT], [HOME2, B], [HOME, B], [B, C], [HOME, D], [D, E], [E, C],
    // A chain without a home, with a second connection.
    [100, 101], [101, 102], [102, 101],
  ],
  { groups: [{ hub: NEXT }], unknowns: [{ system: HOME, sig_id: "ABC-123" }, { system: 102, sig_id: "DEF-456" }] },
);

/** How `m`'s lines are drawn in both tree directions, three rows per line. */
function savedText(name: string, m: ShownMap): string {
  const across = treePicture(m, "left-to-right").lines;
  const down = byId(treePicture(m, "top-to-bottom").lines);
  const round = (n: number) => Number(n.toFixed(2));
  const drawn = ({ source, target, dashed, route, label }: PictureLine) =>
    [
      `  ${source} > ${target}`,
      svgPath(route),
      label && `${round(label.x)},${round(label.y)} ${label.shift}`,
      dashed && "dashed",
    ]
      .filter(Boolean)
      .join("  ");
  return [`# ${name}`, ...across.flatMap((l) => [l.id, drawn(l), drawn(down[l.id])])].join("\n");
}

const SAVED_HEADER = `\
How the tree draws every line (tree.test.ts, #689): its ID, then a row left to right and a row top to
bottom, each with the cards it runs from and to, its route, where its label goes and how far the label is
moved off that spot (in percent of its own size), and whether it is dashed.

If this test fails after a change that wasn't meant to change the tree's lines, undo that instead of
saving them. To save them on purpose: npx vitest run src/lib/tree.test.ts -u`;

test("the tree draws every line as it always has, in both tree directions", async () => {
  expect(TEST_MAPS).toHaveLength(8);
  const saved = [
    SAVED_HEADER,
    ...TEST_MAPS.map(({ name, start }) =>
      savedText(name, { ...start, systems: start.systems.map((id) => ({ id })), groups: [] }),
    ),
    savedText("odds and ends", ODDS_AND_ENDS),
  ];
  await expect(`${saved.join("\n\n")}\n`).toMatchFileSnapshot("./treeLines.txt");
});
