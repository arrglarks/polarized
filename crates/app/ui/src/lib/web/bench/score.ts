/**
 * What a drawing of the map scores, and how far apart two drawings are (#644).
 * Knows nothing of how it was made, so it can judge any layout.
 */

export interface Point {
  x: number;
  y: number;
}
/** Left, top, right, bottom. */
export type Box = readonly [number, number, number, number];

export interface Card {
  /** The app's node ID: a system ID, `unknown:<system>/<sig>` or `group:<hub>`. */
  id: string;
  x: number;
  y: number;
  width: number;
  height: number;
}
export interface Line {
  id: string;
  source: string;
  target: string;
  /** The line as drawn, cut into straight pieces short enough to look the same. */
  points: Point[];
}
export interface Label {
  line: string;
  box: Box;
}
export interface Drawing {
  cards: Card[];
  lines: Line[];
  labels: Label[];
}

export interface Score {
  /** Places where two lines cross. */
  crossings: number;
  /** Times a line passes behind a card that isn't one of its ends. */
  behind: number;
  /** Pairs of lines that run on top of each other, so one hides the other. */
  hidden: number;
  /** Pairs of cards that overlap. */
  overlaps: number;
  /** Labels that overlap a card or another label. */
  labels: number;
  /** Total length of the lines, px. */
  length: number;
  /** Size of the box around cards and lines, in millions of px. */
  area: number;
}

export interface Move {
  /** Cards in both drawings. */
  cards: number;
  /** Share that stayed where they were on screen (within 1 px). */
  stayed: number;
  /** Share that moved further than a card's width on screen. */
  far: number;
  /** Average distance moved on screen, px. */
  distance: number;
  /** Share of card pairs that swapped left/right or above/below. */
  swapped: number;
  /** Homes that moved on the map, before the view follows. */
  homes: number;
}

/** Closer than this to a card both lines end at, they are still leaving it. */
const NEAR_CARD = 16;
/** Lines closer than this look like one. */
const SAME_LINE = 3;

export function score(d: Drawing): Score {
  const cards = new Map(d.cards.map((c) => [c.id, c]));
  const boxes = d.cards.map(boxOf);
  const lineBoxes = d.lines.map((l) => around(l.points));
  let [crossings, hidden, behind, overlaps] = [0, 0, 0, 0];
  for (let i = 0; i < d.lines.length; i++) {
    const p = d.lines[i];
    for (let j = 0; j < i; j++) {
      if (!meet(lineBoxes[i], lineBoxes[j], SAME_LINE)) continue;
      const q = d.lines[j];
      if (onTop(p, q)) {
        hidden++;
        continue;
      }
      const shared = [p.source, p.target]
        .filter((id) => id === q.source || id === q.target)
        .map((id) => boxOf(cards.get(id)!));
      crossings += crossingPoints(p.points, q.points).filter(
        (x) => !shared.some((b) => inside(x, b, NEAR_CARD)),
      ).length;
    }
    d.cards.forEach((c, k) => {
      if (c.id === p.source || c.id === p.target) return;
      if (meet(lineBoxes[i], boxes[k], 0) && passes(p.points, boxes[k])) behind++;
    });
  }
  for (let i = 0; i < boxes.length; i++) {
    for (let j = 0; j < i; j++) if (meet(boxes[i], boxes[j], -0.5)) overlaps++;
  }
  const labels = d.labels.filter(
    (l, i) =>
      boxes.some((b) => meet(l.box, b, -0.5)) ||
      d.labels.some((m, j) => i !== j && meet(l.box, m.box, -0.5)),
  ).length;
  const all = [...boxes, ...lineBoxes];
  const width = Math.max(...all.map((b) => b[2])) - Math.min(...all.map((b) => b[0]));
  const height = Math.max(...all.map((b) => b[3])) - Math.min(...all.map((b) => b[1]));
  const length = d.lines.reduce((sum, l) => sum + lengthOf(l.points), 0);
  return { crossings, behind, hidden, overlaps, labels, length, area: (width * height) / 1e6 };
}

/**
 * How far cards moved from `before` to `after`. On screen, the view follows
 * card `follow`, so it stays put and the rest move relative to it.
 */
export function move(before: Drawing, after: Drawing, follow: number, homes: number[]): Move {
  const was = new Map(before.cards.map((c) => [c.id, c]));
  const both = after.cards.filter((c) => was.has(c.id)).map((c) => [was.get(c.id)!, c] as const);
  const [from, to] = both.find(([, c]) => c.id === String(follow)) ?? [{ x: 0, y: 0 }, { x: 0, y: 0 }];
  const distances = both.map(([p, q]) => Math.hypot(q.x - p.x - (to.x - from.x), q.y - p.y - (to.y - from.y)));
  const share = (n: number, of: number) => (of === 0 ? 0 : n / of);
  let swapped = 0;
  for (let i = 0; i < both.length; i++) {
    for (let j = 0; j < i; j++) {
      const [[p, p2], [q, q2]] = [both[i], both[j]];
      if (flips(p.x - q.x, p2.x - q2.x) || flips(p.y - q.y, p2.y - q2.y)) swapped++;
    }
  }
  const isHome = new Set(homes.map(String));
  return {
    cards: both.length,
    stayed: share(distances.filter((x) => x < 1).length, both.length),
    far: share(both.filter(([, c], i) => distances[i] > c.width).length, both.length),
    distance: share(distances.reduce((a, b) => a + b, 0), both.length),
    swapped: share(swapped, (both.length * (both.length - 1)) / 2),
    homes: both.filter(([p, q]) => isHome.has(q.id) && Math.hypot(q.x - p.x, q.y - p.y) >= 1).length,
  };
}

/** Whether two cards that were clearly one way round are now clearly the other. */
function flips(was: number, is: number): boolean {
  return (was > 1 && is < -1) || (was < -1 && is > 1);
}

function boxOf(c: Card): Box {
  return [c.x, c.y, c.x + c.width, c.y + c.height];
}

function around(points: Point[]): Box {
  const [xs, ys] = [points.map((p) => p.x), points.map((p) => p.y)];
  return [Math.min(...xs), Math.min(...ys), Math.max(...xs), Math.max(...ys)];
}

/** Whether two boxes meet with `room` added around them. */
function meet(a: Box, b: Box, room: number): boolean {
  return a[0] < b[2] + room && b[0] < a[2] + room && a[1] < b[3] + room && b[1] < a[3] + room;
}

function inside(p: Point, b: Box, room: number): boolean {
  return p.x > b[0] - room && p.x < b[2] + room && p.y > b[1] - room && p.y < b[3] + room;
}

function lengthOf(points: Point[]): number {
  return points.slice(1).reduce((sum, p, i) => sum + Math.hypot(p.x - points[i].x, p.y - points[i].y), 0);
}

/** Whether more than half of the shorter line runs on top of the other. */
function onTop(a: Line, b: Line): boolean {
  const [short, long] = lengthOf(a.points) < lengthOf(b.points) ? [a, b] : [b, a];
  const spots = evenly(short.points, 40);
  const on = spots.filter((p) => distanceTo(p, long.points) < SAME_LINE).length;
  return on > spots.length / 2;
}

/** `n` points spread evenly along a line. */
function evenly(points: Point[], n: number): Point[] {
  const step = lengthOf(points) / n;
  const out: Point[] = [];
  let next = step / 2;
  for (let i = 1; i < points.length; i++) {
    const [p, q] = [points[i - 1], points[i]];
    const size = Math.hypot(q.x - p.x, q.y - p.y);
    while (next <= size && size > 0) {
      out.push({ x: p.x + ((q.x - p.x) * next) / size, y: p.y + ((q.y - p.y) * next) / size });
      next += step;
    }
    next -= size;
  }
  return out;
}

/** How far `p` is from the nearest point of `line`. */
export function distanceTo(p: Point, line: Point[]): number {
  let best = Infinity;
  for (let i = 1; i < line.length; i++) {
    const [a, b] = [line[i - 1], line[i]];
    const [dx, dy] = [b.x - a.x, b.y - a.y];
    const size = dx * dx + dy * dy;
    const t = size === 0 ? 0 : Math.max(0, Math.min(1, ((p.x - a.x) * dx + (p.y - a.y) * dy) / size));
    best = Math.min(best, Math.hypot(p.x - a.x - t * dx, p.y - a.y - t * dy));
  }
  return best;
}

/** Where two lines cross. A point exactly on the other line counts as past it. */
function crossingPoints(a: Point[], b: Point[]): Point[] {
  const side = (p: Point, q: Point, r: Point) =>
    (q.x - p.x) * (r.y - p.y) - (q.y - p.y) * (r.x - p.x) >= 0;
  const found: Point[] = [];
  for (let i = 1; i < a.length; i++) {
    const [p, q] = [a[i - 1], a[i]];
    for (let j = 1; j < b.length; j++) {
      const [r, s] = [b[j - 1], b[j]];
      if (Math.max(p.x, q.x) < Math.min(r.x, s.x) || Math.max(r.x, s.x) < Math.min(p.x, q.x)) continue;
      if (Math.max(p.y, q.y) < Math.min(r.y, s.y) || Math.max(r.y, s.y) < Math.min(p.y, q.y)) continue;
      if (side(p, q, r) === side(p, q, s) || side(r, s, p) === side(r, s, q)) continue;
      const d = (q.x - p.x) * (s.y - r.y) - (q.y - p.y) * (s.x - r.x);
      if (d === 0) continue;
      const t = ((r.x - p.x) * (s.y - r.y) - (r.y - p.y) * (s.x - r.x)) / d;
      found.push({ x: p.x + t * (q.x - p.x), y: p.y + t * (q.y - p.y) });
    }
  }
  return found;
}

/** Whether a line passes through a box, ignoring its outermost pixel. */
function passes(points: Point[], [l, t, r, b]: Box): boolean {
  const box: Box = [l + 1, t + 1, r - 1, b - 1];
  for (let i = 1; i < points.length; i++) {
    const [p, q] = [points[i - 1], points[i]];
    let [from, to] = [0, 1];
    for (const [start, d, low, high] of [
      [p.x, q.x - p.x, box[0], box[2]],
      [p.y, q.y - p.y, box[1], box[3]],
    ]) {
      if (d === 0) {
        if (start < low || start > high) to = -1;
        continue;
      }
      const [u, v] = [(low - start) / d, (high - start) / d];
      from = Math.max(from, Math.min(u, v));
      to = Math.min(to, Math.max(u, v));
    }
    if (from < to) return true;
  }
  return false;
}
