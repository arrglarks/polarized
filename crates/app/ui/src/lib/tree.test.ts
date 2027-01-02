import { afterEach, describe, expect, test, vi } from "vitest";
import { LABEL_BOX } from "./labelSpot";
import type { FindSignature } from "./leadingSignature";
import { CARD, routeEnd, svgPath, type Box, type LabelSpot, type PictureLine, type Point, type ShownMap } from "./picture";
import { treePicture } from "./tree";
import { SAVED_TREES } from "./web/bench/maps";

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

    expect(Object.keys(cards).sort()).toEqual(["7", "709", "group:7", "unknown:709/ABC-123"]);
    expect(cards["group:7"].x).toBeGreaterThan(cards["7"].x + CARD.width);
  });

  test("a group whose hub isn't shown has neither card nor line", () => {
    const { cards, lines } = treePicture(map([HOME], [HOME], [], { groups: [{ hub: NEXT }] }), "left-to-right");

    expect(Object.keys(cards)).toEqual(["709"]);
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
    const off = (p: Point, card: string) => ({ x: p.x - cards[card].x, y: p.y - cards[card].y });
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
    const boxes = Object.entries(cards).map(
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

  test("two or three connections between the same systems have a label each", () => {
    const twice = map([HOME], [HOME, A], [[HOME, A]]);
    twice.connections.push({ id: "second", a: HOME, b: A, collapsed: false });
    expect(overlaps(twice)).toEqual([]);
    twice.connections.push({ id: "third", a: A, b: HOME, collapsed: false });
    expect(overlaps(twice)).toEqual([]);
  });

  test("three connections between two cards of one row have a label each, on their own lines", () => {
    const three = siblings([B, A], ["1", "2", "3"]);
    const lines = byId(treePicture(three, "top-to-bottom").lines);

    expect(overlaps(three)).toEqual([]);
    for (const id of ["1", "2", "3"]) expect(offLine(lines[id].label!, lines[id])).toBeLessThan(0.1);
  });

  // #724: with 8 systems that makes 17 connections. There used to be no spot left for some labels.
  test("no label covers another below a hub with three connections to one system and two to each other", () => {
    for (let count = 1; count <= 14; count++) {
      for (let three = 0; three < count; three++) {
        expect(overlaps(crowdedHub(count, three)), `${count} systems, three connections to number ${three}`).toEqual([]);
      }
    }
  });

  test("below such a hub, the label of each further connection is on its own line or starts there", () => {
    const lines = treePicture(crowdedHub(8, 4), "top-to-bottom").lines;
    const further = lines.filter((l) => !l.id.endsWith(" first"));

    expect(further).toHaveLength(9);
    for (const line of further) {
      expect(offLine(line.label!, line), line.id).toBeLessThan(1);
      expect([-50, 0, 50], line.id).toContain(line.label!.shift[0]);
      expect(line.label!.shift[1], line.id).toBe(0);
    }
  });

  test("a covered label of an arc makes room for the others", () => {
    const row = map([HOME], [HOME, A, B, C], [[HOME, A], [HOME, B], [HOME, C]]);
    const arcs: [number, number][] = [[A, C], [A, C], [B, C], [B, C], [B, C]];
    row.connections.push(...arcs.map(([a, b], i) => ({ id: `arc ${i}`, a, b, collapsed: false })));
    expect(overlaps(row)).toEqual([]);
  });

  test("where labels are not covered they stay, whatever goes on at another hub", () => {
    // Beside the hub, a chain of its own with a second connection, a loop and arcs between neighbours.
    const chain = map([HOME2], [HOME2, A, B, C], [[HOME2, A], [HOME2, B], [A, C], [B, C], [A, B]]);
    chain.connections.push(
      { id: "again", a: HOME2, b: A, collapsed: false },
      { id: "arc", a: A, b: B, collapsed: false },
    );
    const labelsBeside = (hub: ShownMap) => {
      const { cards, lines } = treePicture(
        {
          ...chain,
          homes: [HOME2, HOME],
          systems: [...chain.systems, ...hub.systems],
          connections: [...chain.connections, ...hub.connections],
        },
        "top-to-bottom",
      );
      const own = new Set(chain.connections.map((c) => c.id));
      expect(cards[HOME2].x).toBeLessThan(cards[HOME].x);
      return lines.filter((l) => own.has(l.id)).map(({ id, label }) => ({ id, label }));
    };
    expect(labelsBeside(crowdedHub(8, 4))).toEqual(labelsBeside(map([HOME], [HOME], [])));
  });
});

/** HOME, connected twice to each of `count` systems, and three times to the
 * one with number `three`. */
function crowdedHub(count: number, three: number): ShownMap {
  const ids = [...Array(count).keys()].map((i) => 100 + i);
  const m = map([HOME], [HOME, ...ids], []);
  m.connections = ids.flatMap((b, i) =>
    ["first", "second", "third"].slice(0, i === three ? 3 : 2).map((nth) => ({ id: `${b} ${nth}`, a: HOME, b, collapsed: false })),
  );
  return m;
}

/** Seven systems next to each other, all connected to HOME, with more
 * connections, `ids`, between two of them. The tree has 101 first and A last. */
function siblings([a, b]: readonly [number, number], ids: readonly string[]): ShownMap {
  const row = [A, B, C, D, E, 100, 101];
  const m = map([HOME], [HOME, ...row], row.map((id) => [HOME, id]));
  m.connections.push(...ids.map((id) => ({ id, a, b, collapsed: false })));
  return m;
}

/** `steps` + 1 points along `line`, from its source to its target. */
function pointsOf({ route: { from, curves } }: PictureLine, steps = 200): Point[] {
  expect(curves).toHaveLength(1);
  const [{ c1, c2, to }] = curves;
  return [...Array(steps + 1).keys()].map((i) => {
    const t = i / steps;
    const at = (axis: "x" | "y") =>
      (1 - t) ** 3 * from[axis] + 3 * (1 - t) ** 2 * t * c1[axis] + 3 * (1 - t) * t ** 2 * c2[axis] + t ** 3 * to[axis];
    return { x: at("x"), y: at("y") };
  });
}

/** How far `p` is from the nearest of `line`'s points. */
const offLine = (p: Point, line: PictureLine) =>
  Math.min(...pointsOf(line, 1000).map((q) => Math.hypot(p.x - q.x, p.y - q.y)));

describe("connections between the same two systems (#688 D25)", () => {
  /** HOME with `ids` connected to A, handed over in that order, and every other one stored from A's end. */
  const joined = (ids: string[]) => {
    const m = map([HOME], [HOME, A], []);
    m.connections = ids.map((id, i) => ({ id, ...(i % 2 ? { a: A, b: HOME } : { a: HOME, b: A }), collapsed: false }));
    return m;
  };

  test.each([
    ["left-to-right", ["first", "second"], [-10, 10]],
    ["left-to-right", ["first", "second", "third"], [-20, 0, 20]],
    ["top-to-bottom", ["first", "second"], [-10, 10]],
    ["top-to-bottom", ["first", "second", "third"], [-20, 0, 20]],
  ] as const)("%s, %j leave and arrive 20 px apart, in the order of their IDs", (direction, ids, offs) => {
    for (const given of [[...ids], [...ids].reverse()]) {
      const { cards, lines } = treePicture(joined(given), direction);
      const off = (p: Point, card: string) =>
        direction === "left-to-right"
          ? p.y - cards[card].y - CARD.height / 2
          : p.x - cards[card].x - CARD.width / 2;

      expect(lines.map((l) => l.id)).toEqual(ids);
      expect(lines.map((l) => off(l.route.from, l.source))).toEqual(offs);
      expect(lines.map((l) => off(l.route.curves.at(-1)!.to, l.target))).toEqual(offs);
    }
  });

  // Moved straight down or across, two steep lines would run into one.
  test.each(["left-to-right", "top-to-bottom"] as const)("%s, they stay apart all the way, however steep they are", (direction) => {
    // A fan of nine, and three of its cards next to each other joined too.
    const fan = [...Array(9).keys()].map((i) => 100 + i);
    const spokes = fan.map((id): [number, number] => [HOME, id]);
    const links: [number, number][] = [...spokes, [106, 107], [107, 108], [106, 108]];
    const m = map([HOME], [HOME, ...fan], links);
    m.connections.push(...m.connections.map((c) => ({ ...c, id: `${c.id} again` })));
    const lines = byId(treePicture(m, direction).lines);

    for (const [a, b] of links) {
      const [one, other] = [pointsOf(lines[`${a}:${b}`]), pointsOf(lines[`${a}:${b} again`])];
      const gaps = one.map((p) => Math.min(...other.map((q) => Math.hypot(p.x - q.x, p.y - q.y))));
      if (a === HOME) expect(gaps[100], `${a}:${b}`).toBeCloseTo(20, 1);
      // In their bends they are nearer, but never so near that one is under
      // the other's click area, 10 px to each side.
      expect(Math.min(...gaps), `${a}:${b}`).toBeGreaterThan(11);
    }
  });

  test("left to right, each has a label on its own line, one under the other", () => {
    const { lines } = treePicture(joined(["first", "second", "third"]), "left-to-right");
    const labels = lines.map((l) => l.label!);

    expect(labels.map((l) => l.shift)).toEqual([[0, 0], [0, 0], [0, 0]]);
    for (const [i, line] of lines.entries()) expect(offLine(labels[i], line)).toBeLessThan(1);
    expect(labels[1].y - labels[0].y).toBe(20);
    expect(labels[2].y - labels[1].y).toBe(20);
  });

  test("left to right, between two cards in one column, the labels are beside the upper card, not behind the cards", () => {
    // Siblings of a hub, so their own labels are at their left.
    const { cards, lines } = treePicture(siblings([B, A], ["1", "2", "3"]), "left-to-right");
    const three = ["1", "2", "3"].map((id) => byId(lines)[id]);

    expect(cards[A].x).toBe(cards[B].x);
    for (const line of three) {
      expect(line.label!.x).toBeGreaterThan(cards[A].x + CARD.width);
      expect(line.label!.shift).toEqual([50, 0]);
      expect(line.label!.y).toBe(line.route.from.y);
    }
    // The siblings' own stay where they are without the three.
    expect(byId(lines)[`${HOME}:${B}`].label!.shift).toEqual([-50, 0]);
  });

  test("top to bottom, the first has its label above the lower card, the others on their own lines", () => {
    const { cards, lines } = treePicture(joined(["first", "second", "third"]), "top-to-bottom");
    const [first, ...others] = lines.map((l) => l.label!);

    expect(first.x).toBe(cards[A].x + CARD.width / 2);
    for (const [i, label] of others.entries()) expect(offLine(label, lines[i + 1])).toBeLessThan(1);
    const ys = [first, ...others].map((l) => l.y).sort((p, q) => p - q);
    expect(ys[1] - ys[0]).toBeGreaterThanOrEqual(LABEL_BOX.height);
    expect(ys[2] - ys[1]).toBeGreaterThanOrEqual(LABEL_BOX.height);
  });
});

// One curve from side to side, as between other cards, has no room for three there.
describe.each([
  ["left-to-right", "column", "right of"],
  ["top-to-bottom", "row", "below"],
] as const)("%s, connections between two cards of one %s (#714)", (direction, _, beside) => {
  /** A spot's place along the column or row, and how far `beside` the cards it is. */
  const placed = (p: Point, card: Point) =>
    direction === "left-to-right"
      ? { along: p.y - card.y - CARD.height / 2, out: p.x - card.x - CARD.width }
      : { along: p.x - card.x - CARD.width / 2, out: p.y - card.y - CARD.height };

  test.each([
    ["next to each other", [B, A], ["1", "2"], [40, 20], 17],
    ["next to each other", [B, A], ["1", "2", "3"], [60, 40, 20], 17],
    // With three cards between them. Under 10 px, one would be under the other's click area.
    ["far apart", [E, A], ["1", "2"], [40, 20], 10],
    ["far apart", [E, A], ["1", "2", "3"], [60, 40, 20], 10],
  ] as const)(`%s, %j: %j are arcs ${beside} the cards, one inside the other`, (_, pair, ids, depths, nearest) => {
    const { cards, lines } = treePicture(siblings(pair, ids), direction);
    const [from, to] = pair.map((id) => cards[id]);
    const arcs = ids.map((id) => byId(lines)[id]);
    const points = arcs.map((line) => pointsOf(line, 400));
    const offs = ids.map((_, i) => (i - (ids.length - 1) / 2) * 20);

    arcs.forEach((line, i) => {
      expect([line.source, line.target]).toEqual(pair.map(String));
      expect(placed(line.route.from, from)).toEqual({ along: offs[i], out: 1 });
      expect(placed(line.route.curves.at(-1)!.to, to)).toEqual({ along: offs.at(-1 - i), out: 1 });
      // Never behind a card, those between the two included.
      expect(Math.min(...points[i].map((p) => placed(p, from).out))).toBe(1);
      expect(placed(points[i][200], from).out).toBeCloseTo(depths[i], 6);
    });
    for (const [i, line] of points.slice(1).entries()) {
      const gaps = line.map((p) => Math.min(...points[i].map((q) => Math.hypot(p.x - q.x, p.y - q.y))));
      expect(gaps[200]).toBeCloseTo(20, 6);
      expect(Math.min(...gaps)).toBeGreaterThan(nearest);
    }
  });

  test("a single one is drawn as it always was, from side to side", () => {
    const { cards, lines } = treePicture(siblings([B, A], ["1"]), direction);
    const { route } = byId(lines)["1"];

    expect(placed(route.from, cards[B])).toEqual({ along: 0, out: 1 });
    expect(placed(route.curves[0].to, cards[A]).out).toBe(direction === "left-to-right" ? -CARD.width - 1 : -CARD.height - 1);
  });
});

describe("the signature that leads into a system (#805)", () => {
  /** How wide a signature is in the labels' font, in px. */
  const WIDE = { ABC: 25, "ABC-123": 50 };
  const boxAt = ({ x, y, shift }: LabelSpot, width: number, height: number): Box => {
    const [left, top] = [x + (shift[0] / 100 - 0.5) * width, y + (shift[1] / 100 - 0.5) * height];
    return [left, top, left + width, top + height];
  };
  const signatureBox = ({ route, signatures }: PictureLine): Box => {
    const [end, { text, offset, shift }] = [routeEnd(route), signatures!.target!];
    return boxAt({ x: end.x + offset.x, y: end.y + offset.y, shift }, WIDE[text as keyof typeof WIDE], 12);
  };
  const labelBox = ({ label }: PictureLine, width: number = LABEL_BOX.width) => boxAt(label!, width, LABEL_BOX.height);
  const overlap = (p: Box, q: Box) => p[0] < q[2] && q[0] < p[2] && p[1] < q[3] && q[1] < p[3];
  /** Every connection has one, written like `text`. */
  const all = (text: keyof typeof WIDE): FindSignature => (line, from) => ({ text, title: `${line} from ${from}` });
  const DIRECTIONS = ["left-to-right", "top-to-bottom"] as const;

  test.each([
    ["left-to-right", { x: -1, y: CARD.height / 2, shift: [-50, 0] }],
    ["top-to-bottom", { x: CARD.width / 2, y: -1, shift: [0, -50] }],
  ] as const)("%s, it is on the line, at the edge of the card it leads into", (direction, at) => {
    const { cards, lines } = treePicture(map([HOME], [HOME, NEXT], [[HOME, NEXT]]), direction, all("ABC"));
    const [{ route, signatures }] = lines;
    const signature = signatures?.target;
    const [end, card] = [routeEnd(route), cards[NEXT]];

    expect({ x: end.x + signature!.offset.x - card.x, y: end.y + signature!.offset.y - card.y, shift: signature!.shift }).toEqual(at);
  });

  test("it is the one in the system nearer the home, and another one with another home", () => {
    const links: [number, number][] = [[A, B], [B, C]];
    const titles = (home: number) =>
      treePicture(map([home], [A, B, C], links), "left-to-right", all("ABC")).lines.map((l) => l.signatures!.target!.title);

    expect(titles(A)).toEqual([`${A}:${B} from ${A}`, `${B}:${C} from ${B}`]);
    expect(titles(C)).toEqual([`${A}:${B} from ${B}`, `${B}:${C} from ${C}`]);
  });

  test("lines outside the tree, to unknown systems and to folded groups have none", () => {
    const m = map([HOME], [HOME, A, B], [[HOME, A], [HOME, B], [A, B]], {
      unknowns: [{ system: A, sig_id: "ABC-123" }],
      groups: [{ hub: B }],
    });
    const connections = new Set(m.connections.map((c) => c.id));
    const known: FindSignature = (line, from) => (connections.has(line) ? all("ABC")(line, from) : null);

    for (const direction of DIRECTIONS) {
      const { lines } = treePicture(m, direction, known);
      expect(lines).toHaveLength(5);
      expect(lines.filter((l) => l.signatures).map((l) => l.id)).toEqual([`${HOME}:${A}`, `${HOME}:${B}`].sort());
    }
  });

  test("a line whose signature isn't known is drawn as it always was", () => {
    const m = map([HOME], [HOME, NEXT, A, B], [[HOME, NEXT], [NEXT, A], [NEXT, B]]);
    for (const direction of DIRECTIONS) {
      const { lines } = treePicture(m, direction, () => null);
      expect(lines.map((l) => l.signatures ?? null)).toEqual([null, null, null]);
      expect(lines.map((l) => l.label)).toEqual(treePicture(m, direction).lines.map((l) => l.label));
    }
  });

  /** HOME with `count` connections to A, as many to B, and A with more systems. */
  const parallel = (count: number) => {
    const m = map([HOME], [HOME, A, B, C, D, E], [[A, C], [A, D], [A, E]]);
    for (const to of [A, B]) {
      for (let i = 0; i < count; i++) m.connections.push({ id: `${to} ${i}`, a: HOME, b: to, collapsed: false });
    }
    return m;
  };

  test.each(DIRECTIONS)("%s, each of several connections between two systems has its own, clear of the others", (direction) => {
    for (const [text, counts] of [["ABC", [2, 3, 4]], ["ABC-123", [2, 3]]] as const) {
      for (const count of counts) {
        const { lines } = treePicture(parallel(count), direction, all(text));
        const boxes = lines.map(signatureBox);
        expect(boxes).toHaveLength(2 * count + 3);
        for (const [i, p] of boxes.entries()) {
          for (const q of boxes.slice(i + 1)) expect(overlap(p, q), `${count} × ${text}`).toBe(false);
        }
      }
    }
  });

  // Top to bottom a label avoids everything. Left to right only its own line is
  // asked for, and 90 px is about what a label with no ⚠ takes.
  test("left to right, no signature is under its line's label, whichever end that is at", () => {
    const maps = {
      "in the middle": map([HOME], [HOME, NEXT], [[HOME, NEXT]]),
      "at the source": map([HOME], [HOME, NEXT, A, B], [[HOME, NEXT], [NEXT, A], [NEXT, B]]),
      "at the target": map([HOME], [HOME, A, B, C], [[HOME, A], [HOME, B], [HOME, C]]),
      "side by side": parallel(3),
    };
    for (const [name, m] of Object.entries(maps)) {
      for (const text of ["ABC", "ABC-123"] as const) {
        const { cards, lines } = treePicture(m, "left-to-right", all(text));
        for (const line of lines) {
          const label = labelBox(line, 90);
          expect(overlap(label, signatureBox(line)), `${name}, ${text}, ${line.id}`).toBe(false);
          for (const { x, y } of Object.values(cards)) {
            expect(overlap(label, [x, y, x + CARD.width, y + CARD.height]), `${name}, ${text}, ${line.id}`).toBe(false);
          }
        }
      }
    }
  });

  test("left to right, the label of a line outside the tree makes room for it too", () => {
    // A has the label of its line from B at its left, where HOME's signature is.
    const m = map([HOME], [HOME, A, B, C, D], [[HOME, A], [HOME, B], [A, B], [B, C], [B, D]]);
    for (const text of ["ABC", "ABC-123"] as const) {
      const { lines } = treePicture(m, "left-to-right", all(text));
      const into = lines.filter((l) => l.signatures).map(signatureBox);
      const atTarget = lines.filter((l) => l.dashed && l.label!.shift[0] < 0);
      expect(atTarget.length).toBeGreaterThan(0);
      for (const line of atTarget) expect(into.filter((box) => overlap(box, labelBox(line))), line.id).toEqual([]);
    }
  });

  test("top to bottom, no label is over any signature", () => {
    const pairs = [HOME, A, B, C].flatMap((a, i, all) => all.slice(i + 1).map((b): [number, number] => [a, b]));
    const maps = [parallel(2), parallel(4), crowdedHub(6, 2), map([HOME], [HOME, A, B, C], pairs)];
    for (const m of maps) {
      for (const text of ["ABC", "ABC-123"] as const) {
        const { lines } = treePicture(m, "top-to-bottom", all(text));
        const into = lines.filter((l) => l.signatures).map(signatureBox);
        expect(into.length).toBeGreaterThan(2);
        for (const line of lines) expect(into.filter((box) => overlap(box, labelBox(line))), line.id).toEqual([]);
      }
    }
  });
});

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
  expect(SAVED_TREES).toHaveLength(8);
  const saved = [
    SAVED_HEADER,
    ...SAVED_TREES.map(({ name, start }) =>
      savedText(name, { ...start, systems: start.systems.map((id) => ({ id })), groups: [] }),
    ),
    savedText("odds and ends", ODDS_AND_ENDS),
  ];
  await expect(`${saved.join("\n\n")}\n`).toMatchFileSnapshot("./treeLines.txt");
});
