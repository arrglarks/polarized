/**
 * Where the web puts the lines' labels (#688 D22): on the middle of the line,
 * or as near to it along the line as there is room, or else beside it.
 */
import { groupCardId, type LineRoute, type PictureLine, type Point } from "../picture";
import type { Places } from "./stack";
import { boxOf, meet, mix, passes, spotOn, type Box, type Drawn } from "./stroke";

/** The width of each line's label in px, by the line's ID. A line that shows none is left out. */
export type LabelWidths = Readonly<Record<string, number>>;

/** A label's height, with a little air. */
const HEIGHT = 16;
/** Room for what a line without a text may say later, such as "XL · 3h". */
const NO_TEXT = 40;
/** Spots along a line are this far apart, starting from its middle. */
const STEP = 10;
/** Pieces a curve is cut into. */
const PIECES = 24;
/** Between a line and a label beside it: no more than takes it past a card. */
const BESIDE = [5, 17, 29, 41];
/** Labels keep this far from lines that aren't theirs, and from cards if they can. */
const FROM_LINES = 2;
const FROM_CARDS = 4;
/** What a card, another label or another line on a label costs (D22). */
const COST = { covered: 12, struck: 1.5 };
/** And what makes a spot less nice: each px from the middle, not being on the line, each px from it, and a card right beside it. */
const LESS_NICE = { perPx: 1 / 240, beside: 2.5, perPxOff: 1 / 12, tight: 0.6 };
/** How often every label is looked at again, once the others have moved. */
const ROUNDS = 4;

interface Spot extends Point {
  box: Box;
  /** What its place on the line costs. */
  cost: number;
  /** What the cards and other lines there cost, worked out when it is first needed. */
  there: { wrong: number; tight: number } | null;
}

interface Label {
  /** Which line it belongs to. */
  line: number;
  /** Where it could go, nicest first. */
  spots: Spot[];
  /** Where it was, if its line still goes the same way. */
  was: Spot | null;
  at: Spot | null;
}

/** The picture before, as far as labels go on from it. One that was saved has no lines. */
interface Before {
  cards: Places;
  lines?: readonly PictureLine[];
}

/**
 * `lines`, between the cards at `places`, with a spot for each label. If no
 * card and no line has changed since `previous`, every label stays, however
 * long its text is by now (D23). Otherwise one whose line hasn't changed
 * leaves its spot only for one with less on it.
 */
export function placeLabels(
  lines: readonly PictureLine[], places: Places, widths: LabelWidths, previous: Before | null,
): PictureLine[] {
  const before = new Map(previous?.lines?.map((l) => [l.id, l]));
  const spotBefore = (l: PictureLine) => {
    const was = before.get(l.id);
    return was && sameRoute(was.route, l.route) ? was.label : null;
  };
  if (previous && before.size === lines.length && samePlaces(previous.cards, places) &&
    lines.every((l) => !hasLabel(l) || spotBefore(l) !== null)) {
    return lines.map((l) => ({ ...l, label: spotBefore(l) }));
  }

  const drawn = lines.map((l) => drawnOf(l.route));
  const isAlone = (l: PictureLine) => lines.every((o) => o === l || o.source !== l.source || o.target !== l.target);
  const labels = lines.flatMap((l, line): Label[] => {
    if (!hasLabel(l)) return [];
    const width = widths[l.id] ?? NO_TEXT;
    const [was, spots] = [spotBefore(l), spotsOn(drawn[line], width, isAlone(l))];
    const at = was && spotAt(was, width, 0);
    return [{ line, spots, was: at, at }];
  });
  const shows = ({ line }: Label) => Object.hasOwn(widths, lines[line].id);
  const cards = Object.values(places).map(boxOf);
  // Labels without a text take no room from the others.
  settle(labels.filter(shows), [], cards, drawn);
  settle(labels.filter((l) => !shows(l)), labels.filter(shows), cards, drawn);

  const spots = new Map(labels.map((l) => [l.line, l.at!]));
  return lines.map((l, i) => {
    const at = spots.get(i);
    return at === undefined ? l : { ...l, label: { x: at.x, y: at.y, shift: [0, 0] } };
  });
}

/** Gives each of `labels` its spot, among those of `taken`, which stay. */
function settle(labels: readonly Label[], taken: readonly Label[], cards: readonly Box[], drawn: readonly Drawn[]): void {
  const thereAt = (s: Spot, line: number) => (s.there ??= {
    wrong: COST.covered * cards.filter((c) => meet(s.box, c, 0)).length +
      COST.struck * drawn.filter((d, i) => i !== line && passes(d, s.box, FROM_LINES)).length,
    tight: cards.some((c) => meet(s.box, c, FROM_CARDS)) ? LESS_NICE.tight : 0,
  });
  for (let round = 0; round < ROUNDS; round++) {
    let moved = false;
    for (const label of labels) {
      const others = [...taken, ...labels].flatMap((o) => (o !== label && o.at !== null ? [o.at.box] : []));
      const wrongAt = (s: Spot) =>
        thereAt(s, label.line).wrong + COST.covered * others.filter((o) => meet(s.box, o, 0)).length;
      let best = label.spots[0];
      let least = Infinity;
      for (const s of label.spots) {
        if (s.cost >= least) break;
        const cost = s.cost + wrongAt(s) + thereAt(s, label.line).tight;
        if (cost < least) [best, least] = [s, cost];
      }
      if (label.was !== null && wrongAt(label.was) <= wrongAt(best)) best = label.was;
      if (best !== label.at) [label.at, moved] = [best, true];
    }
    if (!moved) break;
  }
}

/** Whether a line can have a label: all but the one to folded dead ends. */
function hasLabel({ source, target }: PictureLine): boolean {
  return target !== groupCardId(Number(source));
}

function samePlaces(p: Places, q: Places): boolean {
  const ids = Object.keys(p);
  return ids.length === Object.keys(q).length &&
    ids.every((id) => Object.hasOwn(q, id) && p[id].x === q[id].x && p[id].y === q[id].y);
}

function sameRoute(p: LineRoute, q: LineRoute): boolean {
  const same = (a: Point, b: Point) => a.x === b.x && a.y === b.y;
  return same(p.from, q.from) && p.curves.length === q.curves.length &&
    p.curves.every((c, i) => same(c.c1, q.curves[i].c1) && same(c.c2, q.curves[i].c2) && same(c.to, q.curves[i].to));
}

/** `route` cut into straight pieces. */
function drawnOf(route: LineRoute): Drawn {
  const points = [route.from.x, route.from.y];
  for (let i = 1; i <= route.curves.length * PIECES; i++) {
    const { x, y } = spotOn(route, i / PIECES);
    points.push(x, y);
  }
  const box: [number, number, number, number] = [Infinity, Infinity, -Infinity, -Infinity];
  for (let i = 0; i < points.length; i += 2) {
    box[0] = Math.min(box[0], points[i]);
    box[1] = Math.min(box[1], points[i + 1]);
    box[2] = Math.max(box[2], points[i]);
    box[3] = Math.max(box[3], points[i + 1]);
  }
  return { points, box };
}

/** The spot for a label `width` wide with its middle at `x`, `y`. */
function spotAt({ x, y }: Point, width: number, cost: number): Spot {
  return { x, y, box: [x - width / 2, y - HEIGHT / 2, x + width / 2, y + HEIGHT / 2], cost, there: null };
}

/**
 * Where a label `width` wide could go on the line `drawn`, nicest first, and
 * beside it if it is `alone` between its cards: a label beside one of several
 * lines would look like the next one's.
 */
function spotsOn(drawn: Drawn, width: number, alone: boolean): Spot[] {
  const spots: Spot[] = [];
  const add = (x: number, y: number, cost: number) => {
    spots.push(spotAt({ x: Math.round(x * 10) / 10, y: Math.round(y * 10) / 10 }, width, cost));
  };
  for (const { p, across, far } of stepsAlong(drawn)) {
    const cost = far * LESS_NICE.perPx;
    add(p.x, p.y, cost);
    if (!alone) continue;
    const half = (Math.abs(across.x) * width + Math.abs(across.y) * HEIGHT) / 2;
    for (const room of BESIDE) {
      const beside = cost + LESS_NICE.beside + (room - BESIDE[0]) * LESS_NICE.perPxOff;
      for (const off of [room + half, -room - half]) add(p.x + across.x * off, p.y + across.y * off, beside);
    }
  }
  return spots.sort((p, q) => p.cost - q.cost);
}

/** Points along a line from its middle outwards, with the direction across it and how far along it they are from there. */
function stepsAlong({ points }: Drawn): { p: Point; across: Point; far: number }[] {
  const at = [0];
  for (let i = 2; i < points.length; i += 2) {
    const [dx, dy] = [points[i] - points[i - 2], points[i + 1] - points[i - 1]];
    at.push(at[at.length - 1] + Math.sqrt(dx * dx + dy * dy));
  }
  const length = at[at.length - 1];
  const point = (i: number): Point => ({ x: points[2 * i], y: points[2 * i + 1] });
  const steps: { p: Point; across: Point; far: number }[] = [];
  for (let k = 0; k * STEP < length / 2; k++) {
    for (const way of k === 0 ? [0] : [1, -1]) {
      const along = length / 2 + way * k * STEP;
      let i = 1;
      while (i < at.length - 1 && at[i] < along) i++;
      const [from, to, size] = [point(i - 1), point(i), at[i] - at[i - 1] || 1];
      steps.push({
        p: mix(from, to, (along - at[i - 1]) / size),
        across: { x: (from.y - to.y) / size, y: (to.x - from.x) / size },
        far: k * STEP,
      });
    }
  }
  return steps;
}
