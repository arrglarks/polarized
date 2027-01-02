/**
 * What a drawing of the map scores (#644). Knows nothing of how it was made,
 * so it can judge any layout.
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
  /** The signatures on its lines (#806), one at each end at most. */
  signatures: Label[];
}

export interface Score {
  /** Places where two lines cross. */
  crossings: number;
  /** Times a line passes behind a card that isn't one of its ends. */
  behind: number;
  /** Pairs of lines that run on top of each other, so one hides the other. */
  hidden: number;
  /** Labels that overlap a card or another label. */
  labels: number;
  /** Signatures that overlap a card, a label or another signature. */
  signatures: number;
  /** Total length of the lines, px. */
  length: number;
}

/** Closer than this to a card both lines end at, they are still leaving it. */
const NEAR_CARD = 16;
/** Lines closer than this look like one. */
const SAME_LINE = 3;

export function score(d: Drawing): Score {
  const cards = new Map(d.cards.map((c) => [c.id, c]));
  const boxes = d.cards.map(boxOf);
  const lineBoxes = d.lines.map((l) => around(l.points));
  let [crossings, hidden, behind] = [0, 0, 0];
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
  const covered = (l: Label, others: readonly Label[]) =>
    boxes.some((b) => meet(l.box, b, -0.5)) || others.some((o) => o !== l && meet(l.box, o.box, -0.5));
  const labels = d.labels.filter((l) => covered(l, d.labels)).length;
  const signatures = d.signatures.filter((s) => covered(s, [...d.labels, ...d.signatures])).length;
  const length = d.lines.reduce((sum, l) => sum + lengthOf(l.points), 0);
  return { crossings, behind, hidden, labels, signatures, length };
}

function boxOf(c: Card): Box {
  return [c.x, c.y, c.x + c.width, c.y + c.height];
}

function around(points: Point[]): Box {
  const [xs, ys] = [points.map((p) => p.x), points.map((p) => p.y)];
  return [Math.min(...xs), Math.min(...ys), Math.max(...xs), Math.max(...ys)];
}

/** Whether two boxes meet with `room` added around them. */
export function meet(a: Box, b: Box, room: number): boolean {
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
