// Section 7 of #688: how an update plays. Every test sets the time itself.
import { expect, test } from "vitest";
import { distance, pointsOn, straight } from "./lineRoute";
import { Motion, type MapContents, type Moment, type Scene } from "./motion";
import { CARD, signatureSpot, unknownCardId, groupCardId, type LineRoute, type Picture, type Point } from "./picture";
import { treePicture } from "./tree";
import { TEST_MAPS } from "./web/bench/maps";
import { play } from "./web/bench/model";
import { web, type WebMap } from "./web/web";

type Places = Record<string, readonly [x: number, y: number]>;

/** The middle of the card at `[x, y]`. */
const middle = ([x, y]: readonly [number, number]): Point => ({ x: x + CARD.width / 2, y: y + CARD.height / 2 });

/** A route through `points`, straight from each to the next. */
function through(...points: Point[]): LineRoute {
  const [from, ...rest] = points;
  let at = from;
  return {
    from,
    curves: rest.map((to) => {
      const on = (f: number) => ({ x: at.x + (to.x - at.x) * f, y: at.y + (to.y - at.y) * f });
      const curve = { c1: on(1 / 3), c2: on(2 / 3), to };
      at = to;
      return curve;
    }),
  };
}

/** A picture with `places`, and a line between the middles of each of
 * `lines`' two cards (or along `routes`), its label in the middle. */
function picture(places: Places, lines: Record<string, [string, string]> = {}, routes: Record<string, LineRoute> = {}): Picture {
  return {
    cards: Object.fromEntries(Object.entries(places).map(([id, [x, y]]) => [id, { x, y }])),
    lines: Object.entries(lines).map(([id, [source, target]]) => {
      const [p, q] = [middle(places[source]), middle(places[target])];
      return {
        id,
        source,
        target,
        route: routes[id] ?? through(p, q),
        label: { x: (p.x + q.x) / 2, y: (p.y + q.y) / 2, shift: [0, 0] as const },
        dashed: false,
      };
    }),
  };
}

type Contents = Partial<Record<"systems" | "homes", number[]>> & {
  /** `[id, a, b]`, and the signature claimed in `a`. */
  connections?: [id: string, a: number, b: number, sig?: string][];
  collapsed?: string[];
  unknowns?: [system: number, sig: string][];
  deadEnds?: Record<number, number[]>;
};

function contents({ homes = [], systems = [], connections = [], collapsed = [], unknowns = [], deadEnds = {} }: Contents): MapContents {
  return {
    homes,
    systems: systems.map((id) => ({ id })),
    connections: connections.map(([id, a, b, sig]) => ({
      id,
      a,
      b,
      collapsed: collapsed.includes(id),
      a_wormhole: { system: a, sig_id: sig ?? null },
      b_wormhole: { system: b, sig_id: null },
    })),
    unknowns: unknowns.map(([system, sig_id]) => ({ system, sig_id })),
    dead_ends: Object.entries(deadEnds).map(([hub, systems]) => ({ hub: Number(hub), systems })),
  };
}

const scene = (map: Contents, drawn: Picture): Scene => ({ map: contents(map), picture: drawn });

const cardAt = (moment: Moment, id: string | number) => {
  const card = moment.cards[id];
  return card && [card.x, card.y];
};
const places = ({ cards, lines }: Moment) => ({ cards, lines });
const lineOf = (moment: Moment, id: string) => moment.lines.find((l) => l.id === id)!;
const startOf = (route: LineRoute) => route.from;
const endOf = (route: LineRoute) => route.curves.at(-1)!.to;

/** When the update of a test arrives. */
const T0 = 10_000;

const pair = { systems: [1, 2], connections: [["1:2", 1, 2]] } satisfies Contents;
const pairLine = { "1:2": ["1", "2"] } as Record<string, [string, string]>;

test("cards glide straight to their new places in ½ s, starting and ending slowly", () => {
  const before = scene(pair, picture({ 1: [0, 0], 2: [300, 0] }, pairLine));
  const after = scene(pair, picture({ 1: [0, 0], 2: [300, 400] }, pairLine));
  const motion = Motion.still(before).update(after, T0);

  expect(cardAt(motion.at(T0), 2)).toEqual([300, 0]);
  expect(cardAt(motion.at(T0 + 250), 2)).toEqual([300, 200]);
  expect(cardAt(motion.at(T0 + 500), 2)).toEqual([300, 400]);
  expect(motion.movesUntil).toBe(T0 + 500);
  const [, early] = cardAt(motion.at(T0 + 50), 2);
  const [, late] = cardAt(motion.at(T0 + 450), 2);
  expect(early).toBeGreaterThan(0);
  expect(early).toBeLessThan(20);
  expect(late).toBeGreaterThan(380);
  expect(late).toBeLessThan(400);
  expect(cardAt(motion.at(T0 + 250), 1)).toEqual([0, 0]);
});

test("what goes fades in place in the first ¼ s", () => {
  const before = scene(pair, picture({ 1: [0, 0], 2: [300, 0] }, pairLine));
  const after = scene({ systems: [1] }, picture({ 1: [0, 200] }));
  const motion = Motion.still(before).update(after, T0);

  expect(motion.at(T0).cards[2]).toMatchObject({ x: 300, y: 0, opacity: 1 });
  expect(lineOf(motion.at(T0), "1:2").opacity).toBe(1);
  const half = motion.at(T0 + 125);
  expect(half.cards[2]).toMatchObject({ x: 300, y: 0, opacity: 0.5 });
  expect(lineOf(half, "1:2")).toMatchObject({ opacity: 0.5, route: before.picture.lines[0].route });
  const gone = motion.at(T0 + 250);
  expect(gone.cards[2]).toBeUndefined();
  expect(gone.lines).toEqual([]);
  // What stays is still on its way.
  expect(cardAt(gone, 1)).toEqual([0, 100]);
});

test("an update that changes no place and no line plays nothing", () => {
  const drawn = picture({ 1: [0, 0], 2: [300, 0] }, pairLine);
  const before = Motion.still(scene(pair, drawn));
  const same = before.update(scene(pair, structuredClone(drawn)), T0);
  expect(same.movesUntil).toBeLessThanOrEqual(T0);
  const collapsed = before.update(scene({ ...pair, collapsed: ["1:2"] }, structuredClone(drawn)), T0);
  expect(collapsed.movesUntil).toBeLessThanOrEqual(T0);
  expect(collapsed.at(T0).cards).toEqual(before.at(T0).cards);
  expect(collapsed.at(T0).lines).toEqual(before.at(T0).lines);
});

test("a new card comes out from under the card it hangs on", () => {
  const three = { systems: [1, 2, 3], connections: [["1:2", 1, 2], ["2:3", 2, 3]] } satisfies Contents;
  const before = scene(pair, picture({ 1: [0, 0], 2: [300, 0] }, pairLine));
  const after = scene(three, picture({ 1: [0, 0], 2: [300, 100], 3: [600, 100] }, { ...pairLine, "2:3": ["2", "3"] }));
  const motion = Motion.still(before).update(after, T0);

  expect(motion.at(T0).cards[3]).toMatchObject({ x: 300, y: 0, opacity: 0, under: true });
  // Halfway between card 2, which has come to (300, 50), and its place.
  expect(cardAt(motion.at(T0 + 250), 3)).toEqual([450, 75]);
  expect(motion.at(T0 + 250).cards[3].opacity).toBe(1);
  expect(motion.at(T0 + 500).cards[3]).toMatchObject({ x: 600, y: 100, opacity: 1, under: false });
  // Its line runs from one card to the other all the way.
  const line = lineOf(motion.at(T0), "2:3").route;
  expect(startOf(line)).toEqual(middle([300, 0]));
  expect(endOf(line)).toEqual(middle([300, 0]));
});

test("new cards in a row all come from the nearest card that was there", () => {
  const four = { systems: [1, 2, 3, 4], connections: [["1:2", 1, 2], ["2:3", 2, 3], ["3:4", 3, 4], ["1:4", 1, 4]] } satisfies Contents;
  const before = scene({ systems: [1] }, picture({ 1: [0, 0] }));
  const lines = { "1:2": ["1", "2"], "2:3": ["2", "3"] } as Record<string, [string, string]>;
  const after = scene(four, picture({ 1: [0, 0], 2: [300, 0], 3: [600, 0] }, lines));
  const start = Motion.still(before).update(after, T0).at(T0);
  expect([2, 3].map((id) => cardAt(start, id))).toEqual([[0, 0], [0, 0]]);
});

test("of two cards it hangs on, a new card comes from the nearer one", () => {
  const before = scene({ systems: [1, 2] }, picture({ 1: [0, 0], 2: [900, 0] }));
  const three = { systems: [1, 2, 3], connections: [["1:3", 1, 3], ["2:3", 2, 3]] } satisfies Contents;
  const after = scene(three, picture({ 1: [0, 0], 2: [900, 0], 3: [600, 0] }, { "1:3": ["1", "3"], "2:3": ["2", "3"] }));
  expect(cardAt(Motion.still(before).update(after, T0).at(T0), 3)).toEqual([900, 0]);
});

test("a new card that hangs on nothing fades in at its place", () => {
  const before = scene({ systems: [1] }, picture({ 1: [0, 0] }));
  const after = scene({ systems: [1, 2] }, picture({ 1: [0, 0], 2: [0, 200] }));
  const motion = Motion.still(before).update(after, T0);
  expect(motion.at(T0).cards[2]).toMatchObject({ x: 0, y: 200, opacity: 0 });
  expect(motion.at(T0 + 250).cards[2]).toMatchObject({ x: 0, y: 200, opacity: 0.5 });
});

/** Hub 1 with dead ends 11 and 12, folded and unfolded. */
const hub = {
  systems: [1, 11, 12],
  connections: [["1:11", 1, 11], ["1:12", 1, 12]],
  deadEnds: { 1: [11, 12] },
} satisfies Contents;
const GROUP = groupCardId(1);
const folded = scene(hub, picture({ 1: [0, 0], [GROUP]: [300, 0] }, { [GROUP]: ["1", GROUP] }));
const unfolded = scene(
  hub,
  picture({ 1: [0, 100], 11: [300, 0], 12: [300, 200] }, { "1:11": ["1", "11"], "1:12": ["1", "12"] }),
);

test("a hub's dead ends come out from under the folded card, and go back under it", () => {
  const out = Motion.still(folded).update(unfolded, T0);
  expect(out.at(T0).cards[12]).toMatchObject({ x: 300, y: 0, under: true });
  expect(cardAt(out.at(T0 + 250), 12)).toEqual([300, 100]);
  expect(out.at(T0 + 125).cards[GROUP]).toMatchObject({ x: 300, y: 0, opacity: 0.5 });
  expect(out.at(T0 + 250).cards[GROUP]).toBeUndefined();

  const back = Motion.still(unfolded).update(folded, T0);
  expect(back.at(T0).cards[12]).toMatchObject({ x: 300, y: 200, opacity: 1, under: true });
  expect(back.at(T0 + 250).cards[12]).toMatchObject({ x: 300, y: 100, opacity: 1 });
  expect(cardAt(back.at(T0 + 499), 12)[1]).toBeCloseTo(0, 1);
  expect(back.at(T0 + 500).cards[12]).toBeUndefined();
  // The folded card is there by the time they arrive, not before they leave.
  expect(back.at(T0).cards[GROUP]).toMatchObject({ x: 300, y: 0, opacity: 0 });
  expect(back.at(T0 + 499).cards[GROUP].opacity).toBeCloseTo(1, 1);
  // Their lines stay on them.
  expect(endOf(lineOf(back.at(T0 + 499), "1:12").route).x).toBeCloseTo(middle([300, 0]).x, 0);
});

test("a dead end that gets a card of its own comes out from under the folded card", () => {
  const after = scene(
    { ...hub, deadEnds: { 1: [11] } },
    picture({ 1: [0, 0], [GROUP]: [300, 50], 12: [300, 200] }, { [GROUP]: ["1", GROUP], "1:12": ["1", "12"] }),
  );
  const motion = Motion.still(folded).update(after, T0);
  expect(cardAt(motion.at(T0), 12)).toEqual([300, 0]);
  expect(motion.at(T0 + 250).cards[GROUP]).toMatchObject({ x: 300, y: 25, opacity: 1 });
});

test("a system that two unknown ones turned out to be plays from the one whose place the web gives it (#688 D4)", () => {
  // The map may list its unknown systems and connections in any order.
  const were: Contents = { systems: [1, 2], homes: [1], connections: [["1:2", 1, 2]], unknowns: [[2, "DEF-456"], [1, "ABC-123"]] };
  const are: Contents = { ...were, systems: [1, 2, 9], connections: [["2:9", 2, 9, "DEF-456"], ["1:9", 1, 9, "ABC-123"], ["1:2", 1, 2]], unknowns: [] };
  const mapOf = (c: Contents): WebMap => ({ ...contents(c), unfolded: [] });
  const before = web(null, mapOf(were));
  const after = web(before, mapOf(are));
  const place = after.placed[9];
  expect(Object.values(before.cards)).toContainEqual(place);
  const motion = Motion.still(scene(were, before)).update(scene(are, after), T0);
  expect(motion.at(T0).cards[9]).toMatchObject({ ...place, opacity: 1 });
});

const unknown = { system: 1, sig_id: "ABC-123" };
const GHOST = unknownCardId(unknown);

test("an unknown system that becomes known keeps its place and its line, by the claimed signature", () => {
  const before = scene(
    { systems: [1], unknowns: [[1, "ABC-123"], [1, "DEF-456"]] },
    picture(
      { 1: [0, 0], [GHOST]: [300, 0], "unknown:1/DEF-456": [300, 200] },
      { [GHOST]: ["1", GHOST], "unknown:1/DEF-456": ["1", "unknown:1/DEF-456"] },
    ),
  );
  // Two arrive at once. Listed first, and new next to the same system, is one that claims nothing.
  const after = scene(
    { systems: [1, 8, 9], connections: [["1:8", 1, 8], ["1:9", 1, 9, "ABC-123"]], unknowns: [[1, "DEF-456"]] },
    picture(
      { 1: [0, 0], 8: [300, 400], 9: [300, 0], "unknown:1/DEF-456": [300, 200] },
      // The line may be drawn from its other end.
      { "1:8": ["1", "8"], "1:9": ["9", "1"], "unknown:1/DEF-456": ["1", "unknown:1/DEF-456"] },
    ),
  );
  const motion = Motion.still(before).update(after, T0);
  for (const t of [0, 100, 250, 499]) {
    const moment = motion.at(T0 + t);
    expect(moment.cards[9]).toMatchObject({ x: 300, y: 0, opacity: 1, under: false });
    expect(moment.cards[GHOST]).toBeUndefined();
    expect(moment.lines.some((l) => l.id === GHOST)).toBe(false);
    const line = lineOf(moment, "1:9");
    expect(line.opacity).toBe(1);
    expect(startOf(line.route)).toEqual(middle([300, 0]));
    expect(endOf(line.route)).toEqual(middle([0, 0]));
  }
  expect(cardAt(motion.at(T0), 8)).toEqual([0, 0]);

  // With nothing else to play, nothing plays.
  const alone = scene(
    { systems: [1, 9], connections: [["1:9", 1, 9, "ABC-123"]] },
    picture({ 1: [0, 0], 9: [300, 0] }, { "1:9": ["1", "9"] }),
  );
  const ghostAlone = scene(
    { systems: [1], unknowns: [[1, "ABC-123"]] },
    picture({ 1: [0, 0], [GHOST]: [300, 0] }, { [GHOST]: ["1", GHOST] }),
  );
  expect(Motion.still(ghostAlone).update(alone, T0).movesUntil).toBeLessThanOrEqual(T0);
});

test("an unknown system that turns out to be one on the map fades, and its line grows anew", () => {
  const before = scene(
    { ...pair, unknowns: [[1, "ABC-123"]] },
    picture({ 1: [0, 0], 2: [300, 0], [GHOST]: [300, 200] }, { ...pairLine, [GHOST]: ["1", GHOST] }),
  );
  const after = scene(
    { systems: [1, 2], connections: [["1:2", 1, 2], ["1:2@1/ABC-123", 1, 2, "ABC-123"]] },
    picture({ 1: [0, 0], 2: [300, 0] }, { ...pairLine, "1:2@1/ABC-123": ["1", "2"] }),
  );
  const motion = Motion.still(before).update(after, T0);
  expect(motion.at(T0 + 125).cards[GHOST].opacity).toBe(0.5);
  expect(cardAt(motion.at(T0), 2)).toEqual([300, 0]);
  expect(endOf(lineOf(motion.at(T0), "1:2@1/ABC-123").route)).toEqual(middle([0, 0]));
});

// Lines (#688 D38).

/** Points along `route`, close together. */
function along(route: LineRoute): Point[] {
  let from = route.from;
  return route.curves.flatMap(({ c1, c2, to }) => {
    const p = from;
    from = to;
    return Array.from({ length: 21 }, (_, i) => {
      const [t, u] = [i / 20, 1 - i / 20];
      const at = (a: number, b: number, c: number, d: number) => u ** 3 * a + 3 * u * u * t * b + 3 * u * t * t * c + t ** 3 * d;
      return { x: at(p.x, c1.x, c2.x, to.x), y: at(p.y, c1.y, c2.y, to.y) };
    });
  });
}

/** How far `p` is from the nearest of `points`. */
const off = (p: Point, points: Point[]) => Math.min(...points.map((q) => Math.hypot(p.x - q.x, p.y - q.y)));

test("a line bends from its old route into the new one, on its cards all the way", () => {
  const before = scene(pair, picture({ 1: [0, 0], 2: [300, 0] }, pairLine));
  const after = scene(pair, picture({ 1: [0, 100], 2: [300, 400] }, pairLine));
  const motion = Motion.still(before).update(after, T0);

  expect(lineOf(motion.at(T0), "1:2").route).toEqual(before.picture.lines[0].route);
  expect(motion.at(T0 + 500).lines).toMatchObject(after.picture.lines);
  for (const t of [100, 250, 400]) {
    const moment = motion.at(T0 + t);
    const line = lineOf(moment, "1:2");
    const [from, to] = [middle(cardAt(moment, 1) as [number, number]), middle(cardAt(moment, 2) as [number, number])];
    expect(line.opacity).toBe(1);
    expect(off(from, [startOf(line.route)])).toBeLessThan(1e-6);
    expect(off(to, [endOf(line.route)])).toBeLessThan(1e-6);
  }
  // Its label goes along.
  expect(lineOf(motion.at(T0 + 250), "1:2")).toMatchObject({ label: { x: 234, y: 157 }, labelOpacity: 1 });
});

test("a route of one curve bends into one of several without a jump", () => {
  const [p, q] = [middle([0, 0]), middle([600, 0])];
  const round = through(p, { x: 300, y: 300 }, { x: 500, y: 250 }, middle([600, 100]));
  const before = scene(pair, picture({ 1: [0, 0], 2: [600, 0] }, pairLine));
  const after = scene(pair, picture({ 1: [0, 0], 2: [600, 100] }, pairLine, { "1:2": round }));
  for (const [from, to, motion] of [
    [through(p, q), round, Motion.still(before).update(after, T0)],
    [round, through(p, q), Motion.still(after).update(before, T0)],
  ] as const) {
    const [start, end] = [T0 + 0.01, T0 + 499.99].map((t) => along(lineOf(motion.at(t), "1:2").route));
    for (const point of along(from)) expect(off(point, start)).toBeLessThan(20);
    for (const point of along(to)) expect(off(point, end)).toBeLessThan(20);
    for (const point of start) expect(off(point, along(from))).toBeLessThan(20);
    for (const point of end) expect(off(point, along(to))).toBeLessThan(20);
  }
});

/** Two cards that stay put, and a line between them that leaves its straight route by `by` px. */
function jump(by: number) {
  const places: Places = { 1: [0, 0], 2: [600, 0], 3: [0, 500] };
  const three = { ...pair, systems: [1, 2, 3] };
  const [p, q] = [middle(places[1]), middle(places[2])];
  const round = through(p, { x: (p.x + q.x) / 2, y: p.y + by }, q);
  return Motion.still(scene(three, picture(places, pairLine))).update(
    scene(three, picture({ ...places, 3: [0, 700] }, pairLine, { "1:2": round })),
    T0,
  );
}

// The arcs beside a column or row (#714).
test.each(["left-to-right", "top-to-bottom"] as const)("%s, two lines between neighbours bend to make room for a third", (direction) => {
  const drawn = (ids: string[]) => {
    const connections: [string, number, number][] = [["1:2", 1, 2], ["1:3", 1, 3]];
    for (const id of ids) connections.push([id, 2, 3]);
    const map = contents({ homes: [1], systems: [1, 2, 3], connections });
    const shown = { homes: [1], systems: [...map.systems], connections: [...map.connections], unknowns: [], groups: [] };
    return { map, picture: treePicture(shown, direction) };
  };
  const [before, after] = [drawn(["b", "c"]), drawn(["a", "b", "c"])];
  const motion = Motion.still(before).update(after, T0);

  for (const id of ["b", "c"]) {
    const [old, own] = [before, after].map(({ picture }) => picture.lines.find((l) => l.id === id)!.route);
    expect(own).not.toEqual(old);
    expect(lineOf(motion.at(T0), id).route).toEqual(old);
    expect(lineOf(motion.at(T0 + 500), id).route).toEqual(own);
  }
  for (let t = 0; t <= 500; t += 50) {
    const [b, c] = ["b", "c"].map((id) => lineOf(motion.at(T0 + t), id));
    // Bending, not fading over, and never into each other.
    expect([b.opacity, c.opacity]).toEqual([1, 1]);
    const [p, q] = [b, c].map(({ route }) => pointsOn(route, 100));
    expect(Math.min(...p.flatMap((one) => q.map((other) => distance(one, other))))).toBeGreaterThan(17);
  }
});

test("a line fades over if its cards stay put and it jumps more than 25 px", () => {
  const bent = jump(24);
  for (const t of [0, 100, 250, 400]) expect(lineOf(bent.at(T0 + t), "1:2").opacity).toBe(1);

  const over = jump(26);
  const straight = through(middle([0, 0]), middle([600, 0]));
  expect(lineOf(over.at(T0), "1:2")).toMatchObject({ route: straight, opacity: 1 });
  const early = lineOf(over.at(T0 + 100), "1:2");
  expect(early.route).toEqual(straight);
  expect(early.opacity).toBeGreaterThan(0);
  expect(early.opacity).toBeLessThan(1);
  expect(lineOf(over.at(T0 + 250), "1:2").opacity).toBe(0);
  const late = lineOf(over.at(T0 + 400), "1:2");
  expect(late.route.curves).toHaveLength(2);
  expect(late.opacity).toBeGreaterThan(0);
  expect(late.opacity).toBeLessThan(1);
  expect(late.labelOpacity).toBe(late.opacity);
});

test("a line fades over if bending would take it behind a card", () => {
  // Card 2 swings from above card 3 to below it, and the line with it.
  const line = { ...pair, systems: [1, 2, 3] };
  const above: Places = { 1: [0, 300], 2: [800, 0], 3: [400, 300] };
  const below: Places = { ...above, 2: [800, 600] };
  const swing = (third: Places) =>
    Motion.still(scene(line, picture({ ...above, ...third }, pairLine))).update(
      scene(line, picture({ ...below, ...third }, pairLine)),
      T0,
    );
  expect(lineOf(swing({}).at(T0 + 250), "1:2").opacity).toBe(0);
  // With card 3 out of the way it bends.
  expect(lineOf(swing({ 3: [400, 900] }).at(T0 + 250), "1:2").opacity).toBe(1);
});

test("a line that was behind a card before, or is after, may bend there", () => {
  // As the tree's lines pass behind cards anyway.
  const three = { ...pair, systems: [1, 2, 3] };
  const behind = scene(three, picture({ 1: [0, 0], 2: [800, 0], 3: [400, 0] }, pairLine));
  const clear = scene(three, picture({ 1: [0, 0], 2: [800, 500], 3: [400, 0] }, pairLine));
  expect(lineOf(Motion.still(behind).update(clear, T0).at(T0 + 250), "1:2").opacity).toBe(1);
  expect(lineOf(Motion.still(clear).update(behind, T0).at(T0 + 250), "1:2").opacity).toBe(1);
});

test("a new line between two cards already there grows from one end to the other", () => {
  const before = scene({ systems: [1, 2] }, picture({ 1: [0, 0], 2: [300, 0] }));
  const after = scene(pair, picture({ 1: [0, 0], 2: [300, 200] }, pairLine));
  const motion = Motion.still(before).update(after, T0);
  const reach = (t: number) => {
    const { route, opacity } = lineOf(motion.at(T0 + t), "1:2");
    expect(opacity).toBe(1);
    expect(off(startOf(route), [middle([0, 0])])).toBeLessThan(1e-6);
    return endOf(route);
  };
  expect(off(reach(0), [middle([0, 0])])).toBeLessThan(1e-6);
  // Half the way to card 2, which is itself halfway.
  expect(off(reach(250), [{ x: middle([150, 0]).x, y: middle([0, 50]).y }])).toBeLessThan(1);
  expect(off(reach(499.9), [middle([300, 200])])).toBeLessThan(1);
  expect(lineOf(motion.at(T0 + 100), "1:2").labelOpacity).toBe(0);
  expect(lineOf(motion.at(T0 + 490), "1:2").labelOpacity).toBeGreaterThan(0.8);
});

/** `drawn` with the signature `text` on its one line, `x` px right of its end. */
const signed = (drawn: Picture, text: string, x = 0): Picture => ({
  ...drawn,
  lines: drawn.lines.map((l) => ({ ...l, signatures: { target: { text, title: text, offset: { x, y: 0 }, shift: [0, -50] as const } } })),
});

test("a signature stays at the card its line leads to as both move (#805)", () => {
  const before = scene(pair, signed(picture({ 1: [0, 0], 2: [300, 0] }, pairLine), "ABC", 0));
  const after = scene(pair, signed(picture({ 1: [0, 0], 2: [300, 400] }, pairLine), "ABC", 20));
  const motion = Motion.still(before).update(after, T0);
  const from = (t: number) => {
    const moment = motion.at(T0 + t);
    const [spot, card] = [signatureSpot(lineOf(moment, "1:2"), "target")!, middle(cardAt(moment, 2) as [number, number])];
    return [spot.x - card.x, spot.y - card.y].map((n) => Number(n.toFixed(6)));
  };

  // Another one beside it makes it give way, which takes as long as the rest.
  expect([0, 250, 500].map(from)).toEqual([[0, 0], [10, 0], [20, 0]]);
});

test("in the web, the signature at each end stays at its card, whichever way that moves (#806)", () => {
  const both = (drawn: Picture): Picture => ({
    ...drawn,
    lines: drawn.lines.map((l) => {
      const at = (text: string, x: number) => ({ text, title: text, offset: { x, y: 0 }, shift: [0, 0] as const });
      return { ...l, signatures: { source: at("XYZ", 20), target: at("ABC", -20) } };
    }),
  });
  const before = scene(pair, both(picture({ 1: [0, 0], 2: [300, 0] }, pairLine)));
  const after = scene(pair, both(picture({ 1: [0, 100], 2: [300, 400] }, pairLine)));
  const motion = Motion.still(before).update(after, T0);
  for (const t of [0, 200, 400, 500]) {
    const moment = motion.at(T0 + t);
    const line = lineOf(moment, "1:2");
    for (const [card, end, x] of [[1, "source", 20], [2, "target", -20]] as const) {
      const [spot, at] = [signatureSpot(line, end)!, middle(cardAt(moment, card) as [number, number])];
      expect(spot.x - at.x).toBeCloseTo(x, 6);
      expect(spot.y - at.y).toBeCloseTo(0, 6);
    }
  }
});

test("the signature of a new line is at the card before the line is, and fades in with the label (#805)", () => {
  const before = scene({ systems: [1, 2] }, picture({ 1: [0, 0], 2: [300, 0] }));
  const after = scene(pair, signed(picture({ 1: [0, 0], 2: [300, 0] }, pairLine), "ABC"));
  const line = lineOf(Motion.still(before).update(after, T0).at(T0 + 350), "1:2");

  expect(endOf(line.route).x).toBeLessThan(middle([300, 0]).x - 1);
  expect(signatureSpot(line, "target")).toMatchObject(middle([300, 0]));
  expect(line.labelOpacity).toBeCloseTo(0.25, 6);
});

test("an unknown system's signature is on the line as soon as the system is known (#805)", () => {
  const unknown = unknownCardId({ system: 1, sig_id: "ABC-123" });
  const places = { 1: [0, 0], [unknown]: [300, 0] } as Places;
  const before = scene({ systems: [1], unknowns: [[1, "ABC-123"]] }, picture(places, { [unknown]: ["1", unknown] }));
  const now = { systems: [1, 2], connections: [["1:2", 1, 2, "ABC-123"]] } satisfies Contents;
  for (const y of [0, 400]) {
    const after = scene(now, signed(picture({ 1: [0, 0], 2: [300, y] }, pairLine), "ABC"));
    const line = lineOf(Motion.still(before).update(after, T0).at(T0), "1:2");
    expect(line).toMatchObject({ signatures: { target: { text: "ABC" } }, labelOpacity: 1 });
  }
});

test("a line that turns around with a new home has the other system's signature, at that one's card (#805)", () => {
  const places: Places = { 1: [0, 0], 2: [300, 0] };
  const before = scene({ ...pair, homes: [1] }, signed(picture(places, pairLine), "ABC"));
  const turned = signed(picture({ 1: [300, 0], 2: [0, 0] }, { "1:2": ["2", "1"] }), "XYZ");
  const motion = Motion.still(before).update(scene({ ...pair, homes: [2] }, turned), T0);

  for (const t of [0, 250, 500]) {
    const moment = motion.at(T0 + t);
    const line = lineOf(moment, "1:2");
    expect(line.signatures?.target?.text).toBe("XYZ");
    expect(distance(signatureSpot(line, "target")!, middle(cardAt(moment, 1) as [number, number]))).toBeLessThan(1e-6);
  }
});

/** Whether every line of `moment` starts and ends on or right beside its cards. */
function onItsCards({ cards, lines }: Moment): boolean {
  const on = (p: Point, id: string) => {
    const card = cards[id];
    return p.x >= card.x - 2 && p.x <= card.x + CARD.width + 2 && p.y >= card.y - 2 && p.y <= card.y + CARD.height + 2;
  };
  return lines.every((l) => on(startOf(l.route), l.source) && on(endOf(l.route), l.target));
}

test("a line to a card that comes or goes back stays on both cards, while those move", () => {
  // Hub 1 goes 900 px down as its dead ends come out, and back up.
  const edge = (x: number, y: number) => ({ x: x + CARD.width + 1, y: y + CARD.height / 2 });
  const low: Places = { 1: [0, 900], 11: [300, 900], 12: [300, 1000] };
  const routes = {
    "1:11": straight(edge(0, 900), { x: 299, y: 932 }),
    "1:12": straight(edge(0, 900), { x: 299, y: 1032 }),
  };
  const open = scene(hub, picture(low, { "1:11": ["1", "11"], "1:12": ["1", "12"] }, routes));
  const out = Motion.still(folded).update(open, T0);
  const back = Motion.still(open).update(folded, T0);
  for (const t of [0, 100, 200, 250, 300, 400, 499]) {
    const dead = (m: Moment) => ({ ...m, lines: m.lines.filter((l) => l.id !== GROUP) });
    expect(onItsCards(dead(out.at(T0 + t))), `out at ${t}`).toBe(true);
    expect(onItsCards(back.at(T0 + t)), `back at ${t}`).toBe(true);
  }
});

// An update during another (#688 D40).

test("an update during another goes on from where everything is", () => {
  const at = (x: number, y: number) => scene(pair, picture({ 1: [0, 0], 2: [x, y] }, pairLine));
  const first = Motion.still(at(300, 0)).update(at(300, 400), T0);
  const now = first.at(T0 + 200);
  const second = first.update(at(700, 0), T0 + 200);

  const start = second.at(T0 + 200);
  expect(cardAt(start, 2)).toEqual(cardAt(now, 2));
  expect(lineOf(start, "1:2").route).toEqual(lineOf(now, "1:2").route);
  const [x, y] = cardAt(now, 2);
  expect(cardAt(second.at(T0 + 450), 2)).toEqual([(x + 700) / 2, y / 2]);
  expect(second.movesUntil).toBe(T0 + 700);
  expect(cardAt(second.at(T0 + 700), 2)).toEqual([700, 0]);
});

test("a push that changes no place doesn't hold up what is moving", () => {
  const after = scene(pair, picture({ 1: [0, 0], 2: [300, 400] }, pairLine));
  const first = Motion.still(scene(pair, picture({ 1: [0, 0], 2: [300, 0] }, pairLine))).update(after, T0);
  const second = first.update(structuredClone(after), T0 + 200);
  expect(second.movesUntil).toBe(T0 + 500);
  expect(second.at(T0 + 300)).toEqual(first.at(T0 + 300));
});

test("an update during another takes up what is fading, coming and growing", () => {
  const empty = scene({ systems: [1, 3] }, picture({ 1: [0, 0], 3: [0, 300] }));
  const both = scene(
    { systems: [1, 2, 3], connections: [["1:2", 1, 2], ["1:3", 1, 3]] },
    picture({ 1: [0, 0], 2: [300, 0], 3: [0, 300] }, { ...pairLine, "1:3": ["1", "3"] }),
  );
  // What was coming goes, from where it had got to.
  const coming = Motion.still(empty).update(both, T0);
  const now = coming.at(T0 + 100);
  const taken = coming.update(empty, T0 + 100);
  expect(places(taken.at(T0 + 100))).toEqual(places(now));
  expect(cardAt(taken.at(T0 + 200), 2)).toEqual(cardAt(now, 2));
  expect(taken.at(T0 + 200).cards[2].opacity).toBeCloseTo(now.cards[2].opacity * 0.6);
  expect(taken.at(T0 + 350).cards[2]).toBeUndefined();

  // And comes back from there.
  const fading = taken.at(T0 + 200);
  const again = taken.update(both, T0 + 200);
  expect(places(again.at(T0 + 200))).toEqual(places(fading));
  expect(again.at(T0 + 700).cards[2]).toMatchObject({ x: 300, y: 0, opacity: 1 });

  // A line half grown grows on when something else moves.
  const lower = { ...both.picture, cards: { ...both.picture.cards, 2: { x: 300, y: 50 } } };
  const further = coming.update({ ...both, picture: lower }, T0 + 250);
  const grown = (t: number) => endOf(lineOf(further.at(t), "1:3").route).y;
  expect(grown(T0 + 250)).toBeCloseTo(middle([0, 150]).y, 0);
  expect(grown(T0 + 500)).toBeGreaterThan(grown(T0 + 250));
  expect(lineOf(further.at(T0 + 500), "1:3").opacity).toBe(1);
  expect(grown(T0 + 750)).toBe(middle([0, 300]).y);
});

test("dead ends on their way back under the folded card go on there during an update", () => {
  const back = Motion.still(unfolded).update(folded, T0);
  const pushed = scene(hub, picture({ 1: [0, 0], [GROUP]: [500, 0] }, { [GROUP]: ["1", GROUP] }));
  const second = back.update(pushed, T0 + 250);
  expect(cardAt(second.at(T0 + 250), 12)).toEqual([300, 100]);
  expect(cardAt(second.at(T0 + 749), 12)[0]).toBeGreaterThan(499);
});

// Marks (#688 D39).

test("new cards, new lines and collapsed connections are marked for 3 s", () => {
  const before = scene(
    { systems: [1, 2, 3], connections: [["1:2", 1, 2], ["2:3", 2, 3]] },
    picture({ 1: [0, 0], 2: [300, 0], 3: [600, 0] }, { ...pairLine, "2:3": ["2", "3"] }),
  );
  const after = scene(
    {
      systems: [1, 2, 3, 4],
      connections: [["1:2", 1, 2], ["2:3", 2, 3], ["1:3", 1, 3], ["3:4", 3, 4]],
      collapsed: ["1:2"],
      unknowns: [[1, "ABC-123"]],
    },
    picture(
      { 1: [0, 0], 2: [300, 0], 3: [600, 0], 4: [900, 0], [GHOST]: [300, 200] },
      { ...pairLine, "2:3": ["2", "3"], "1:3": ["1", "3"], "3:4": ["3", "4"], [GHOST]: ["1", GHOST] },
    ),
  );
  expect(Motion.still(before).at(T0).marked).toEqual(new Set());
  const motion = Motion.still(before).update(after, T0);
  const marked = new Set(["1:2", "1:3", "3:4", "4", GHOST]);
  expect(motion.at(T0).marked).toEqual(marked);
  expect(motion.at(T0 + 2_999).marked).toEqual(marked);
  expect(motion.marksChange(T0)).toBe(T0 + 3_000);
  expect(motion.at(T0 + 3_000).marked).toEqual(new Set());

  // Still collapsed isn't just collapsed; a later update has marks of its own.
  const five = scene(
    { ...pair, systems: [1, 2, 5], collapsed: ["1:2"] },
    picture({ 1: [0, 0], 2: [300, 0], 5: [0, 400] }, pairLine),
  );
  const later = motion.update(five, T0 + 1_000);
  expect(later.at(T0 + 1_000).marked).toEqual(new Set(["1:2", "5"]));
  expect(later.at(T0 + 3_000).marked).toEqual(new Set(["5"]));
  expect(later.marksChange(T0 + 1_000)).toBe(T0 + 3_000);
  expect(later.marksChange(T0 + 3_000)).toBe(T0 + 4_000);
  expect(later.marksChange(T0 + 4_000)).toBe(Infinity);
});

test("an unknown system that becomes known is marked as new", () => {
  const before = scene(
    { systems: [1], unknowns: [[1, "ABC-123"]] },
    picture({ 1: [0, 0], [GHOST]: [300, 0] }, { [GHOST]: ["1", GHOST] }),
  );
  const after = scene(
    { systems: [1, 9], connections: [["1:9", 1, 9, "ABC-123"]] },
    picture({ 1: [0, 0], 9: [300, 0] }, { "1:9": ["1", "9"] }),
  );
  expect(Motion.still(before).update(after, T0).at(T0).marked).toEqual(new Set(["9", "1:9"]));
});

test("unfolding and folding mark nothing", () => {
  expect(Motion.still(folded).update(unfolded, T0).at(T0).marked).toEqual(new Set());
  expect(Motion.still(unfolded).update(folded, T0).at(T0).marked).toEqual(new Set());
});

test("a folded card is marked if it brings new systems, but not for one more in it", () => {
  const bare = scene({ systems: [1] }, picture({ 1: [0, 0] }));
  expect(Motion.still(bare).update(folded, T0).at(T0).marked).toEqual(new Set([GROUP]));
  const more = scene({ ...hub, systems: [1, 11, 12, 13], deadEnds: { 1: [11, 12, 13] } }, folded.picture);
  expect(Motion.still(folded).update(more, T0).at(T0).marked).toEqual(new Set());
});

// Reduced motion (#688 D43).

test("with reduced motion everything is in its new place at once, with the same marks", () => {
  const three = { systems: [1, 2, 3], connections: [["1:2", 1, 2], ["2:3", 2, 3]] } satisfies Contents;
  const before = scene(pair, picture({ 1: [0, 0], 2: [300, 0] }, pairLine));
  const after = scene(three, picture({ 1: [0, 0], 2: [300, 100], 3: [600, 100] }, { ...pairLine, "2:3": ["2", "3"] }));
  const motion = Motion.still(before).update(after, T0, { reducedMotion: true });
  expect(motion.movesUntil).toBeLessThanOrEqual(T0);
  const { cards, lines, marked } = motion.at(T0);
  expect({ cards, lines }).toMatchObject(after.picture);
  expect(marked).toEqual(new Set(["3", "2:3"]));
  expect(motion.at(T0 + 3_000).marked).toEqual(new Set());
});

// The card held still on screen (#688 D42). `view` is how far the view has
// moved along: a card stands still if it has moved as far.

const homes = { systems: [1, 2, 3], homes: [1, 2] } satisfies Contents;
const homesBefore = scene(homes, picture({ 1: [0, 0], 2: [0, 1000], 3: [300, 0] }));
const homesAfter = scene(homes, picture({ 1: [0, 100], 2: [0, 1400], 3: [300, 800] }));
/** The middle of the screen over home 1, and over home 2. */
const [nearOne, nearTwo] = [{ x: 200, y: 200 }, { x: 200, y: 800 }];

/** The one card of `ids` that stands still on screen from `from` to `to`, as
 * the view moves along. */
function heldOf(motion: Motion, from: number, to: number, ...ids: (string | number)[]): (string | number)[] {
  const onScreen = (id: string | number, t: number) => {
    const { cards, view } = motion.at(t);
    return { x: cards[id].x - view.x, y: cards[id].y - view.y };
  };
  const times = Array.from({ length: 11 }, (_, i) => from + ((to - from) * i) / 10);
  return ids.filter((id) => times.every((t) => distance(onScreen(id, t), onScreen(id, from)) < 1e-9));
}

test("the selected system is held still all the way", () => {
  const motion = Motion.still(homesBefore).update(homesAfter, T0, { looking: { selected: 3, middle: nearOne } });
  expect(motion.at(T0).view).toEqual({ x: 0, y: 0 });
  expect(motion.at(T0 + 250).view).toEqual({ x: 0, y: 400 });
  expect(motion.at(T0 + 500).view).toEqual({ x: 0, y: 800 });
  expect(motion.at(T0 + 9_000).view).toEqual({ x: 0, y: 800 });
  expect(heldOf(motion, T0, T0 + 600, 1, 2, 3)).toEqual([3]);
});

test("without a selected system the home nearest to the middle of the screen is held", () => {
  const near = (middle: Point) =>
    heldOf(Motion.still(homesBefore).update(homesAfter, T0, { looking: { selected: null, middle } }), T0, T0 + 600, 1, 2, 3);
  expect(near(nearOne)).toEqual([1]);
  expect(near(nearTwo)).toEqual([2]);
  // By where the cards are as it starts: home 2 ends up further away.
  expect(near({ x: 0, y: 600 })).toEqual([2]);
});

test("if the selected system goes, or was not there yet, the nearest home takes over", () => {
  const looking = { selected: 3, middle: nearTwo };
  const without = scene({ ...homes, systems: [1, 2] }, picture({ 1: [0, 100], 2: [0, 1400] }));
  expect(heldOf(Motion.still(homesBefore).update(without, T0, { looking }), T0, T0 + 600, 1, 2)).toEqual([2]);
  expect(heldOf(Motion.still(without).update(homesBefore, T0, { looking }), T0, T0 + 600, 1, 2, 3)).toEqual([2]);
});

test("a home that comes or goes with the update isn't held, and with none left nothing is", () => {
  const one = scene({ systems: [1, 3], homes: [1] }, picture({ 1: [0, 100], 3: [300, 800] }));
  const looking = { selected: null, middle: nearTwo };
  expect(heldOf(Motion.still(homesBefore).update(one, T0, { looking }), T0, T0 + 600, 1, 3)).toEqual([1]);
  expect(heldOf(Motion.still(one).update(homesBefore, T0, { looking }), T0, T0 + 600, 1, 3)).toEqual([1]);

  const homeless = scene({ systems: [1, 3] }, picture({ 1: [0, 500], 3: [300, 0] }));
  const motion = Motion.still(one).update(homeless, T0, { looking });
  for (const t of [0, 250, 600]) expect(motion.at(T0 + t).view).toEqual({ x: 0, y: 0 });
});

test("an unknown system that becomes known is held from its old card on, if it is selected", () => {
  const before = scene({ systems: [1], homes: [1], unknowns: [[1, "ABC-123"]] }, picture({ 1: [0, 0], [GHOST]: [300, 0] }, { [GHOST]: ["1", GHOST] }));
  const after = scene({ systems: [1, 9], homes: [1], connections: [["1:9", 1, 9, "ABC-123"]] }, picture({ 1: [0, 0], 9: [300, 50] }, { "1:9": ["1", "9"] }));
  const motion = Motion.still(before).update(after, T0, { looking: { selected: 9, middle: nearOne } });
  expect(heldOf(motion, T0, T0 + 600, 1, 9)).toEqual([9]);
});

/** `folded` or `unfolded` with a home, 5, and 6 besides, in other places. */
function withHome({ map, picture: { cards, lines } }: Scene, y: number): Scene {
  const more = { 5: { x: 0, y: 500 + y }, 6: { x: 300, y: 500 - y } };
  return {
    map: { ...map, homes: [5], systems: [...map.systems, { id: 5 }, { id: 6 }] },
    picture: { cards: { ...cards, ...more }, lines },
  };
}
const [hubFolded, hubUnfolded] = [withHome(folded, 0), withHome(unfolded, 70)];

test("a hub that is unfolded or folded is held, whatever is selected", () => {
  for (const selected of [6, 11, null]) {
    const looking = { selected, middle: { x: 0, y: 500 } };
    const out = Motion.still(hubFolded).update(hubUnfolded, T0, { looking });
    expect(heldOf(out, T0, T0 + 600, 1, 5, 6)).toEqual([1]);
    const back = Motion.still(hubUnfolded).update(hubFolded, T0, { looking });
    expect(heldOf(back, T0, T0 + 600, 1, 5, 6)).toEqual([1]);
  }
});

test("a hub stays held if the map changes while it is still unfolding, but no longer", () => {
  const looking = { selected: 6, middle: { x: 0, y: 500 } };
  const pushed: Scene = {
    ...hubUnfolded,
    picture: { ...hubUnfolded.picture, cards: { ...hubUnfolded.picture.cards, 1: { x: 0, y: 300 }, 6: { x: 300, y: 0 } } },
  };
  const out = Motion.still(hubFolded).update(hubUnfolded, T0, { looking });
  const during = out.update(pushed, T0 + 200, { looking });
  expect(heldOf(during, T0 + 200, T0 + 800, 1, 5, 6)).toEqual([1]);
  const after = out.update(pushed, T0 + 500, { looking });
  expect(heldOf(after, T0 + 500, T0 + 1_100, 1, 5, 6)).toEqual([6]);
});

test("of two hubs, the one unfolded last is held", () => {
  const two = (map: Contents, places: Places) => scene({ systems: [1, 2, 11, 12], deadEnds: { 1: [11], 2: [12] }, ...map }, picture(places));
  const [one, other] = [groupCardId(1), groupCardId(2)];
  const looking = { selected: null, middle: nearOne };
  const first = Motion.still(two({}, { 1: [0, 0], 2: [0, 300], [one]: [300, 0], [other]: [300, 300] })).update(
    two({}, { 1: [0, 50], 2: [0, 400], 11: [300, 0], [other]: [300, 400] }),
    T0,
    { looking },
  );
  const both = first.update(two({}, { 1: [0, 90], 2: [0, 470], 11: [300, 0], 12: [300, 470] }), T0 + 200, { looking });
  expect(heldOf(both, T0 + 200, T0 + 800, 1, 2)).toEqual([2]);
});

test("a folded card that comes or goes without anybody folding holds nothing of its own", () => {
  const looking = { selected: 6, middle: { x: 0, y: 500 } };
  const bare = withHome(scene({ systems: [1] }, picture({ 1: [0, 0] })), 0);
  const imported = withHome(folded, 70);
  expect(heldOf(Motion.still(bare).update(imported, T0, { looking }), T0, T0 + 600, 1, 5, 6)).toEqual([6]);
  expect(heldOf(Motion.still(imported).update(bare, T0, { looking }), T0, T0 + 600, 1, 5, 6)).toEqual([6]);
});

test("the view goes on from where it is in an update during another, whichever card is held", () => {
  const first = Motion.still(homesBefore).update(homesAfter, T0, { looking: { selected: 3, middle: nearOne } });
  const now = first.at(T0 + 200).view;
  expect(now.y).toBeGreaterThan(0);
  // The same card goes on standing still.
  const back = first.update(homesBefore, T0 + 200, { looking: { selected: 3, middle: nearOne } });
  const onScreen = (motion: Motion, t: number) => motion.at(t).cards[3].y - motion.at(t).view.y;
  for (const t of [200, 300, 700]) expect(onScreen(back, T0 + t)).toBeCloseTo(onScreen(first, T0 + 100), 9);
  // Another one starts to.
  const other = first.update(homesBefore, T0 + 200, { looking: { selected: 1, middle: nearOne } });
  expect(other.at(T0 + 200).view).toEqual(now);
  expect(heldOf(other, T0 + 200, T0 + 800, 1, 2, 3)).toEqual([1]);
});

test("a push that changes no place goes on holding the same card", () => {
  const first = Motion.still(homesBefore).update(homesAfter, T0, { looking: { selected: 3, middle: nearOne } });
  const second = first.update(structuredClone(homesAfter), T0 + 200, { looking: { selected: 1, middle: nearOne } });
  expect(second.at(T0 + 300)).toEqual(first.at(T0 + 300));
  expect(second.at(T0 + 600)).toEqual(first.at(T0 + 600));
});

test("once the user pans, the view follows nothing for the rest of that update", () => {
  const looking = { selected: 3, middle: nearOne };
  const first = Motion.still(homesBefore).update(homesAfter, T0, { looking });
  const now = first.at(T0 + 200).view;
  const panned = first.letGo(T0 + 200);
  for (const t of [200, 300, 600]) expect(panned.at(T0 + t).view).toEqual(now);
  expect(panned.at(T0 + 300).cards).toEqual(first.at(T0 + 300).cards);
  // Nor after a push that moves nothing, but the next update has its own.
  expect(panned.update(structuredClone(homesAfter), T0 + 300, { looking }).at(T0 + 600).view).toEqual(now);
  const next = panned.update(homesBefore, T0 + 300, { looking });
  expect(heldOf(next, T0 + 300, T0 + 900, 1, 2, 3)).toEqual([3]);
});

test("with reduced motion the held card is in its place on screen at once", () => {
  const motion = Motion.still(homesBefore).update(homesAfter, T0, {
    reducedMotion: true,
    looking: { selected: 3, middle: nearOne },
  });
  expect(motion.at(T0)).toMatchObject({ cards: homesAfter.picture.cards, view: { x: 0, y: 800 } });
});

// On the tree, whose lines may also be drawn from their other end afterwards.

// A test per map: working out their trees takes most of the time.
test.each(TEST_MAPS)("on test map $name no line leaves its cards, and an update during another makes nothing jump", (map) => {
  /** Where each card and each line's end at each card is. */
  const ends = ({ cards, lines }: Moment) =>
    new Map<string, Point>([
      ...Object.entries(cards),
      ...lines.flatMap(({ id, source, target, whole }): [string, Point][] => [
        [`${id} ${source}`, startOf(whole)],
        [`${id} ${target}`, endOf(whole)],
      ]),
    ]);
  const scenes = play(map).map((s): Scene => {
    const connections = s.connections.map((c) => [c.id, c.a, c.b] as [string, number, number]);
    const unknowns = s.unknowns.map((u) => [u.system, u.sig_id] as [number, string]);
    const shown = { homes: s.homes, systems: s.systems.map((id) => ({ id })), connections: s.connections, unknowns: s.unknowns, groups: [] };
    return scene({ systems: s.systems, connections, unknowns }, treePicture(shown, "left-to-right"));
  });
  for (let i = 2; i < scenes.length; i++) {
    const first = Motion.still(scenes[i - 2]).update(scenes[i - 1], T0);
    const second = first.update(scenes[i], T0 + 180);
    const [before, after] = [ends(first.at(T0 + 180)), ends(second.at(T0 + 180))];
    const jumped = [...after].filter(([key, p]) => before.has(key) && off(p, [before.get(key)!]) > 1e-6);
    expect(jumped, `step ${i}`).toEqual([]);
    for (const t of [180, 300, 430, 600]) {
      const { cards, lines } = second.at(T0 + t);
      // One that fades stays in place, wherever its cards go. One that
      // grows is on both cards as far as its whole route goes.
      const solid = lines.filter((l) => l.opacity === 1).map((l) => ({ ...l, route: l.whole }));
      expect(onItsCards({ ...second.at(T0 + t), cards, lines: solid }), `step ${i}`).toBe(true);
    }
  }
});
