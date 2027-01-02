import { describe, expect, test } from "vitest";
import { CARD, LINE_ENDS, signatureSpot, type Box, type LineEnd, type PictureLine, type Point } from "../picture";
import { link, mapOf } from "./bench/handMade";
import { flattened } from "./bench/rules";
import { distanceTo } from "./bench/score";
import type { SignaturesInto } from "./signatures";
import { web, type Occasion, type Picture, type WebMap } from "./web";

type Places = Record<string, [x: number, y: number]>;

/** As wide as the page draws them. */
const WIDE = { short: 25, full: 50 };
const HIGH = 12;

/** A signature written as `text`, as the page hands it over. */
const sig = (text: string) => ({ text, title: `${text} leads here`, width: text.length > 3 ? WIDE.full : WIDE.short });

/** `map` with its cards at `places`, drawn afresh. The cards stay there, as nothing is new. */
function pictureOf(map: WebMap, places: Places, signatures: SignaturesInto, labelWidths: Occasion["labelWidths"] = {}): Picture {
  const cards = Object.fromEntries(Object.entries(places).map(([id, [x, y]]) => [id, { x, y }]));
  const picture = web({ ...web(null, map), cards, lines: [] }, map, { signatures, labelWidths });
  expect(picture.cards).toEqual(cards);
  return picture;
}

const lineOf = (picture: Picture, id: string) => picture.lines.find((l) => l.id === id)!;

/** What is written at each end of the line `id`, by the card there. */
const textsOn = (picture: Picture, id: string) => {
  const line = lineOf(picture, id);
  return Object.fromEntries(LINE_ENDS.flatMap((end) => {
    const signature = line.signatures?.[end];
    return signature ? [[line[end], signature.text]] : [];
  }));
};

function boxAround({ x, y }: Point, width: number, height: number): Box {
  return [x - width / 2, y - height / 2, x + width / 2, y + height / 2];
}

/** Where the signature at this `end` of `line` is, by its middle. */
function spotOf(line: PictureLine, end: LineEnd): Point {
  const { x, y, shift } = signatureSpot({ whole: line.route, signatures: line.signatures }, end)!;
  expect(shift).toEqual([0, 0]);
  return { x, y };
}

const endAt = (line: PictureLine, card: string): LineEnd => (line.source === card ? "source" : "target");

/** The box of the signature that leads into the card `into` on the line `id`. */
function boxOf(picture: Picture, id: string, into: string): Box {
  const line = lineOf(picture, id);
  const end = endAt(line, into);
  return boxAround(spotOf(line, end), sig(line.signatures![end]!.text).width, HIGH);
}

const cardBox = ([x, y]: readonly [number, number]): Box => [x, y, x + CARD.width, y + CARD.height];
/** Whether two boxes overlap, by more than what adding up tenths is off. */
const overlap = (p: Box, q: Box) => Math.min(p[2] - q[0], q[2] - p[0], p[3] - q[1], q[3] - p[1]) > 1e-6;
/** How far apart two boxes are that don't overlap: 0 if they touch. */
const gap = (p: Box, q: Box) => Math.max(0, p[0] - q[2], q[0] - p[2], p[1] - q[3], q[1] - p[3]);

describe("the signatures at a connection's ends (#806)", () => {
  test.each([
    ["beside", [500, 0]],
    ["below", [0, 400]],
    ["below and beside", [400, 250]],
    ["above", [60, -400]],
  ] as [string, [number, number]][])("each is on the line, touching the card it leads into, with that card %s", (_, at) => {
    const places: Places = { 1: [0, 0], 2: at };
    const picture = pictureOf(mapOf([1, 2], [[1, 2]]), places, { "1-2": { 2: sig("ABC"), 1: sig("XYZ") } });

    expect(textsOn(picture, "1-2")).toEqual({ 1: "XYZ", 2: "ABC" });
    for (const card of ["1", "2"]) {
      const box = boxOf(picture, "1-2", card);
      expect(overlap(box, cardBox(places[card]))).toBe(false);
      expect(gap(box, cardBox(places[card]))).toBeLessThan(2);
      const line = lineOf(picture, "1-2");
      expect(distanceTo(spotOf(line, endAt(line, card)), flattened(line.route))).toBeLessThan(0.5);
    }
  });

  test("one that isn't known shows nothing, and the other still shows", () => {
    const places: Places = { 1: [0, 0], 2: [500, 0], 3: [0, 400] };
    const picture = pictureOf(mapOf([1, 2, 3], [[1, 2], [1, 3]]), places, { "1-2": { 1: sig("XYZ") } });

    expect(textsOn(picture, "1-2")).toEqual({ 1: "XYZ" });
    expect(textsOn(picture, "1-3")).toEqual({});
  });

  test("lines to unknown systems and to folded dead ends have none, those of an unfolded hub do", () => {
    const more = { unknowns: [{ system: 1, sig_id: "ABC-123" }], dead_ends: [{ hub: 1, systems: [2] }] };
    const signatures = { "1-2": { 1: sig("XYZ"), 2: sig("QKD") } };
    const folded = web(null, mapOf([1, 2], [[1, 2]], more), { signatures });
    expect(folded.lines.map((l) => [l.id, l.signatures])).toEqual([["group:1", undefined], ["unknown:1/ABC-123", undefined]]);

    const unfolded = web(folded, mapOf([1, 2], [[1, 2]], { ...more, unfolded: [1] }), { signatures });
    expect(textsOn(unfolded, "1-2")).toEqual({ 1: "XYZ", 2: "QKD" });
    expect(textsOn(unfolded, "unknown:1/ABC-123")).toEqual({});
  });
});

describe("signatures from update to update (#806)", () => {
  test("once an unknown system is known, its signature is at the card that took its place", () => {
    const unknown = mapOf([5], [], { homes: [5], unknowns: [{ system: 5, sig_id: "ABC-123" }] });
    const first = web(null, unknown);
    // Whichever of the two has the lower ID.
    for (const found of [2, 9]) {
      const map = { ...mapOf([5, found]), homes: [5], connections: [link(5, found, "ABC-123")] };
      const id = `5-${found}`;
      const next = web(first, map, { signatures: { [id]: { [found]: sig("ABC") } } });
      expect(next.cards[found]).toEqual(first.cards["unknown:5/ABC-123"]);
      expect(textsOn(next, id)).toEqual({ [found]: "ABC" });
      const { x, y } = next.cards[found];
      expect(gap(boxOf(next, id, String(found)), cardBox([x, y]))).toBeLessThan(2);
    }
  });

  test("another home changes none of them", () => {
    const map = mapOf([1, 2, 3], [[1, 2], [2, 3], [1, 3]], { homes: [1] });
    const signatures = { "1-2": { 1: sig("XYZ"), 2: sig("ABC") }, "2-3": { 3: sig("QKD") }, "1-3": { 1: sig("RMV-277") } };
    const first = web(null, map, { signatures });
    for (const homes of [[1, 3], [3], []]) expect(web(first, { ...map, homes }, { signatures }).lines).toEqual(first.lines);
  });
});

/** The boxes of all signatures in `picture`. */
const allBoxes = (picture: Picture) => picture.lines.flatMap((l) =>
  LINE_ENDS.filter((end) => l.signatures?.[end]).map((end) => ({ line: l, end, box: boxOf(picture, l.id, l[end]) })));

/** Checks that no signature covers another or a card, and that each is on its own line. */
function expectClear(picture: Picture, places: Places) {
  const all = allBoxes(picture);
  for (const [i, { line, end, box }] of all.entries()) {
    const what = `${line.id} at ${line[end]}`;
    for (const o of all.slice(0, i)) expect(overlap(box, o.box), `${what}, ${o.line.id} at ${o.line[o.end]}`).toBe(false);
    for (const [id, at] of Object.entries(places)) expect(overlap(box, cardBox(at)), `${what}, card ${id}`).toBe(false);
    expect(distanceTo(spotOf(line, end), flattened(line.route)), what).toBeLessThan(0.5);
  }
}

describe("signatures with little room (#806)", () => {
  const parallel = (ids: string[], text: string) => ({
    map: { ...mapOf([1, 2]), connections: ids.map((id) => ({ ...link(1, 2), id })) },
    signatures: Object.fromEntries(ids.map((id) => [id, { 1: sig(text), 2: sig(text) }])),
  });

  test.each([
    ["beside", [500, 0]],
    ["below", [0, 300]],
    ["below and beside", [300, 250]],
  ] as [string, [number, number]][])("those of parallel connections move along their lines until they are clear, %s", (_, at) => {
    const places: Places = { 1: [0, 0], 2: at };
    for (const ids of [["a", "b"], ["a", "b", "c"], ["a", "b", "c", "d"]]) {
      for (const text of ["ABC", "ABC-123"]) {
        const { map, signatures } = parallel(ids, text);
        const picture = pictureOf(map, places, signatures);
        expect(allBoxes(picture)).toHaveLength(2 * ids.length);
        expectClear(picture, places);
        // One of them still touches the card.
        const gaps = ids.map((id) => gap(boxOf(picture, id, "2"), cardBox(at)));
        expect(Math.min(...gaps)).toBeLessThan(2);
      }
    }
  });

  test("one moves along its line past another card in its way", () => {
    // The line runs straight down, and card 3 is right of its lower end, but not in its way.
    const places: Places = { 1: [0, 0], 2: [0, 400], 3: [90, 330] };
    const picture = pictureOf(mapOf([1, 2, 3], [[1, 2]]), places, { "1-2": { 2: sig("ABC") } });
    expectClear(picture, places);
    expect(boxOf(picture, "1-2", "2")[3]).toBeGreaterThan(300);
  });

  test.each([
    ["beside", [206, 0]],
    ["below", [0, 84]],
  ] as [string, [number, number]][])("between cards too close for both on the line, one goes beside it, still at its card, %s", (_, at) => {
    const places: Places = { 1: [0, 0], 2: at };
    const picture = pictureOf(mapOf([1, 2], [[1, 2]]), places, { "1-2": { 1: sig("XYZ"), 2: sig("ABC") } });
    const boxes = { 1: boxOf(picture, "1-2", "1"), 2: boxOf(picture, "1-2", "2") };
    expect(overlap(boxes[1], boxes[2])).toBe(false);
    for (const card of [1, 2] as const) {
      expect(gap(boxes[card], cardBox(places[card])), `${card}`).toBeLessThan(2);
      for (const p of Object.values(places)) expect(overlap(boxes[card], cardBox(p)), `${card}`).toBe(false);
    }
  });

  // As near as the web puts two cards, and then some.
  const CLOSE: [string, [number, number]][] = [20, 38, 50, 80, 110].flatMap((room) => [
    [`${room} px beside`, [CARD.width + room, 0]],
    [`${room} px below`, [0, CARD.height + room]],
    [`${room} px below and beside`, [CARD.width + room, CARD.height]],
  ]);

  test.each(CLOSE)("nor do those of parallel connections cover anything between cards that close, %s", (_, at) => {
    const places: Places = { 1: [0, 0], 2: at };
    for (const ids of [["a"], ["a", "b"], ["a", "b", "c"]]) {
      for (const text of ["ABC", "ABC-123"]) {
        const { map, signatures } = parallel(ids, text);
        const picture = pictureOf(map, places, signatures);
        const all = allBoxes(picture);
        for (const [i, { line, end, box }] of all.entries()) {
          const what = `${ids.length} with ${text}: ${line.id} at ${line[end]}`;
          for (const o of all.slice(0, i)) expect(overlap(box, o.box), `${what}, ${o.line.id} at ${o.line[o.end]}`).toBe(false);
          for (const p of Object.values(places)) expect(overlap(box, cardBox(p)), what).toBe(false);
          // It is nearer the card it leads into than the other one.
          const [own, other] = [line[end], line[end === "source" ? "target" : "source"]];
          expect(gap(box, cardBox(places[own])), what).toBeLessThanOrEqual(gap(box, cardBox(places[other])));
        }
      }
    }
  });

  test("beside two parallel lines, each is nearer its own than the other", () => {
    const places: Places = { 1: [0, 0], 2: [206, 0] };
    const { map, signatures } = parallel(["a", "b"], "ABC");
    const picture = pictureOf(map, places, signatures);
    for (const { line, end } of allBoxes(picture)) {
      const [own, other] = [line.id, line.id === "a" ? "b" : "a"]
        .map((id) => distanceTo(spotOf(line, end), flattened(lineOf(picture, id).route)));
      expect(own, `${line.id} at ${line[end]}`).toBeLessThan(other);
    }
  });
});

/** The box of the label on the line `id`, if it is `width` wide. */
const labelBox = (picture: Picture, id: string, width: number) => boxAround(lineOf(picture, id).label!, width, HIGH);

describe("labels make room for signatures (#806)", () => {
  test("one slides along its line, past its own line's or another's", () => {
    // There are 132 px between the cards, for 50 and 70.
    const places: Places = { 1: [0, 0], 2: [300, 0] };
    const map = mapOf([1, 2], [[1, 2]]);
    for (const into of ["1", "2"]) {
      const picture = pictureOf(map, places, { "1-2": { [into]: sig("ABC-123") } }, { "1-2": 70 });
      const label = labelBox(picture, "1-2", 70);
      expect(overlap(label, boxOf(picture, "1-2", into))).toBe(false);
      for (const at of Object.values(places)) expect(overlap(label, cardBox(at))).toBe(false);
      expect(lineOf(picture, "1-2").label!.y).toBeCloseTo(32, 0);
    }
  });

  test("on a line too short for all, both signatures stay and the label goes beside it", () => {
    const places: Places = { 1: [0, 0], 2: [250, 0] };
    const picture = pictureOf(mapOf([1, 2], [[1, 2]]), places, { "1-2": { 1: sig("XYZ"), 2: sig("ABC") } }, { "1-2": 60 });
    expectClear(picture, places);
    const label = labelBox(picture, "1-2", 60);
    for (const into of ["1", "2"]) {
      expect(gap(boxOf(picture, "1-2", into), cardBox(places[into]))).toBeLessThan(2);
      expect(overlap(label, boxOf(picture, "1-2", into))).toBe(false);
      expect(overlap(label, cardBox(places[into]))).toBe(false);
    }
  });
});

describe("when only signatures change (#806)", () => {
  // Two lines that cross in their middles, a short one, and one far away.
  const places: Places = { 1: [0, 0], 2: [600, 400], 3: [600, 0], 4: [0, 400], 5: [-300, 0], 6: [-1000, 0] };
  const map = mapOf([1, 2, 3, 4, 5, 6], [[1, 2], [3, 4], [1, 5], [5, 6]]);
  const labelWidths = { "1-2": 60, "3-4": 60, "1-5": 90, "5-6": 60 };
  const labels = (p: Picture) => Object.fromEntries(p.lines.map((l) => [l.id, l.label]));
  const ways = (p: Picture) => ({ cards: p.cards, routes: p.lines.map((l) => [l.id, l.route]) });
  const before: SignaturesInto = { "1-2": { 2: sig("ABC") }, "5-6": { 5: sig("QKD") } };

  test("no card or line moves, nor any label that none of them covers now", () => {
    const first = pictureOf(map, places, before, labelWidths);
    const changes: SignaturesInto[] = [
      {},
      { "1-2": { 2: sig("ABC-123") }, "5-6": { 5: sig("QKD") } },
      { "1-2": { 1: sig("XYZ"), 2: sig("ABC") }, "3-4": { 3: sig("RMV"), 4: sig("RMV") } },
    ];
    for (const signatures of changes) {
      // By now the labels would be somewhere else, had they been placed again.
      const next = web(first, map, { signatures, labelWidths: { "1-2": 300, "3-4": 300, "1-5": 20, "5-6": 200 } });
      expect(ways(next)).toEqual(ways(first));
      expect(labels(next)).toEqual(labels(first));
    }
  });

  test("a label that one covers now moves out of its way, and no other does", () => {
    const first = pictureOf(map, places, before, labelWidths);
    const signatures = { ...before, "1-5": { 1: sig("RMV-277"), 5: sig("XYZ") } };
    const next = web(first, map, { signatures, labelWidths });
    expect(ways(next)).toEqual(ways(first));
    expect(overlap(labelBox(first, "1-5", 90), boxOf(next, "1-5", "1"))).toBe(true);
    for (const into of ["1", "5"]) expect(overlap(labelBox(next, "1-5", 90), boxOf(next, "1-5", into))).toBe(false);
    expect({ ...labels(next), "1-5": null }).toEqual({ ...labels(first), "1-5": null });
    // And stays there, also once it has gone.
    expect(labels(web(next, map, { signatures, labelWidths }))).toEqual(labels(next));
    expect(labels(web(next, map, { signatures: before, labelWidths }))).toEqual(labels(next));
  });

  test("once the member has lines show something else, every label is placed for what shows now (#586)", () => {
    const signatures = { ...before, "1-5": { 1: sig("RMV-277"), 5: sig("XYZ") } };
    const shows = { all: { signatures, labelWidths, partsKey: "all" }, less: { signatures: {}, labelWidths: { "1-5": 20 }, partsKey: "less" } };
    const drawnFor = (occasion: Occasion) => {
      const cards = Object.fromEntries(Object.entries(places).map(([id, [x, y]]) => [id, { x, y }]));
      return web({ ...web(null, map), cards, lines: [] }, map, occasion);
    };
    const first = drawnFor(shows.all);
    const less = web(first, map, shows.less);
    // Without signatures in its way, the label is back in the middle.
    expect(labels(first)["1-5"]).not.toEqual(labels(drawnFor(shows.less))["1-5"]);
    expect(labels(less)).toEqual(labels(drawnFor(shows.less)));
    expect(ways(less)).toEqual(ways(first));
    const again = web(less, map, shows.all);
    expect(labels(again)).toEqual(labels(first));
    expect(ways(again)).toEqual(ways(first));

    // From then on, time moves none of them.
    const later = web(less, map, { ...shows.less, labelWidths: { "1-2": 300, "1-5": 200 } });
    expect(labels(later)).toEqual(labels(less));
  });

  test("when only time passes, a label that has come to cover one stays", () => {
    const first = pictureOf(map, places, { "1-5": { 1: sig("RMV"), 5: sig("XYZ") } }, { "1-5": 20 });
    const next = web(first, map, { signatures: { "1-5": { 1: sig("RMV"), 5: sig("XYZ") } }, labelWidths: { "1-5": 120 } });
    expect(overlap(labelBox(next, "1-5", 120), boxOf(next, "1-5", "1"))).toBe(true);
    expect(labels(next)).toEqual(labels(first));
  });
});
