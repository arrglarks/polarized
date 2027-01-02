/** The geometry of lines: curves cut into points, and what those meet. */
import { CARD, type Box, type Curve, type LineRoute, type PictureLine, type Point } from "../picture";

/** A line, or a part of one, as straight pieces. */
export interface Drawn {
  /** x and y by turns. */
  points: readonly number[];
  /** Around those points. */
  box: Box;
}

/** A line between two cards while its way is looked for, and what shows of it. */
export interface Stroke extends Drawn {
  /** From the middle of one card to that of the other. */
  whole: LineRoute;
  /** Where it leaves the one card and reaches the other: a whole number for the curve, and how far along it. */
  start: number;
  end: number;
}

/** Pieces a curve is cut into. However it bends, they are hardly half a pixel off it. */
const PIECES = 24;
/** A line starts and ends this far from its cards. */
const OFF_CARD = 1;
/** The cards' corners are rounded, so a line there has to come a bit nearer. */
const ROUNDING = 6;

export function boxOf(card: Point): Box {
  return [card.x, card.y, card.x + CARD.width, card.y + CARD.height];
}

/** What shows of `whole`, which runs from the middle of card `from` to that of card `to`. */
export function strokeOf(whole: LineRoute, from: Point, to: Point): Stroke {
  const steps = whole.curves.length * PIECES;
  // It has left `from` for good before it is drawn, and ends where it first reaches `to`.
  let last = 1;
  while (last < steps && !within(spotOn(whole, last / PIECES), to)) last++;
  let first = last - 1;
  while (first > 0 && !within(spotOn(whole, first / PIECES), from)) first--;
  const start = edge(whole, first / PIECES, (first + 1) / PIECES, from);
  const end = edge(whole, last / PIECES, (last - 1) / PIECES, to);

  const points: number[] = [];
  let [left, top, right, bottom] = [Infinity, Infinity, -Infinity, -Infinity];
  const add = ({ x, y }: Point) => {
    points.push(x, y);
    if (x < left) left = x;
    if (x > right) right = x;
    if (y < top) top = y;
    if (y > bottom) bottom = y;
  };
  add(spotOn(whole, start));
  for (let i = first + 1; i < last; i++) add(spotOn(whole, i / PIECES));
  add(spotOn(whole, end));
  return { whole, start, end, points, box: [left, top, right, bottom] };
}

/** `route` cut into straight pieces. */
export function drawnOf(route: LineRoute): Drawn {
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

/** Tells whether a line is the only one of `lines` between its two cards. */
export function aloneAmong(lines: readonly PictureLine[]): (line: PictureLine) => boolean {
  const pair = (l: PictureLine) => `${l.source} ${l.target}`;
  const joining = new Map<string, number>();
  for (const l of lines) joining.set(pair(l), (joining.get(pair(l)) ?? 0) + 1);
  return (line) => joining.get(pair(line)) === 1;
}

/** The straight piece from `p` to `q`. */
export function piece(p: Point, q: Point): Drawn {
  return {
    points: [p.x, p.y, q.x, q.y],
    box: [Math.min(p.x, q.x), Math.min(p.y, q.y), Math.max(p.x, q.x), Math.max(p.y, q.y)],
  };
}

/** The part of `stroke` that shows, to a tenth of a pixel. */
export function routeOf({ whole, start, end }: Stroke): LineRoute {
  const { from, curves } = partOf(whole, start, end);
  return {
    from: rounded(from),
    curves: curves.map(({ c1, c2, to }) => ({ c1: rounded(c1), c2: rounded(c2), to: rounded(to) })),
  };
}

/** `route` from `start` to `end`: each a whole number for the curve, and how far along it. */
export function partOf(route: LineRoute, start: number, end: number): LineRoute {
  const curves: Curve[] = [];
  for (let i = Math.floor(start); i < end; i++) {
    const from = i === 0 ? route.from : route.curves[i - 1].to;
    curves.push(part(from, route.curves[i], Math.max(0, start - i), Math.min(1, end - i)));
  }
  return { from: spotOn(route, start), curves };
}

/** Whether `p` is on the card at `corner`, or right beside it. */
function within(p: Point, corner: Point): boolean {
  const dx = Math.max(0, Math.abs(p.x - corner.x - CARD.width / 2) - CARD.width / 2 + ROUNDING);
  const dy = Math.max(0, Math.abs(p.y - corner.y - CARD.height / 2) - CARD.height / 2 + ROUNDING);
  return dx * dx + dy * dy < (ROUNDING + OFF_CARD) * (ROUNDING + OFF_CARD);
}

/** Where `whole` leaves `card` between `inside` and `outside`. */
function edge(whole: LineRoute, inside: number, outside: number, card: Point): number {
  for (let i = 0; i < 12; i++) {
    const half = (inside + outside) / 2;
    if (within(spotOn(whole, half), card)) inside = half;
    else outside = half;
  }
  return outside;
}

/** The spot on `route` at `at`, a whole number for the curve, and how far along it. */
export function spotOn({ from, curves }: LineRoute, at: number): Point {
  const i = Math.min(curves.length - 1, Math.floor(at));
  const p = i === 0 ? from : curves[i - 1].to;
  const { c1, c2, to } = curves[i];
  const t = at - i, u = 1 - t;
  const a = u * u * u, b = 3 * u * u * t, c = 3 * u * t * t, d = t * t * t;
  return { x: a * p.x + b * c1.x + c * c2.x + d * to.x, y: a * p.y + b * c1.y + c * c2.y + d * to.y };
}

/** The curve `c` from `from`, but only from `t0` to `t1` of the way. */
function part(from: Point, curve: Curve, t0: number, t1: number): Curve {
  if (t0 === 0 && t1 === 1) return curve;
  const { c1, c2, to } = curve;
  // Mixing with a different `t` at each of the three steps gives the control
  // points of any part of the curve.
  const at = (r: number, s: number, t: number): Point => {
    const [a, b, c] = [mix(from, c1, r), mix(c1, c2, r), mix(c2, to, r)];
    return mix(mix(a, b, s), mix(b, c, s), t);
  };
  return { c1: at(t0, t0, t1), c2: at(t0, t1, t1), to: at(t1, t1, t1) };
}

export function mix(p: Point, q: Point, t: number): Point {
  return { x: p.x + (q.x - p.x) * t, y: p.y + (q.y - p.y) * t };
}

const rounded = (p: Point): Point => ({ x: Math.round(p.x * 10) / 10, y: Math.round(p.y * 10) / 10 });

/** Whether two boxes meet with `room` added around them. */
export function meet(a: Box, b: Box, room: number): boolean {
  return a[0] < b[2] + room && b[0] < a[2] + room && a[1] < b[3] + room && b[1] < a[3] + room;
}

/** Whether the piece from (`px`, `py`) to (`qx`, `qy`) touches `box` grown by `room`. */
export function hits(px: number, py: number, qx: number, qy: number, box: Box, room: number): boolean {
  const left = box[0] - room, top = box[1] - room, right = box[2] + room, bottom = box[3] + room;
  if ((px <= left && qx <= left) || (px >= right && qx >= right)) return false;
  if ((py <= top && qy <= top) || (py >= bottom && qy >= bottom)) return false;
  // Then it does unless all four corners are on the same side of it.
  const dx = qx - px, dy = qy - py;
  const x = (left + right) / 2, y = (top + bottom) / 2;
  const off = dx * (py - y) - dy * (px - x);
  const reach = Math.abs(dx) * (bottom - top) / 2 + Math.abs(dy) * (right - left) / 2;
  return off < reach && off > -reach;
}

/** Whether `s` passes `box`, or comes nearer to it than `room`. */
export function passes(s: Drawn, box: Box, room: number): boolean {
  if (!meet(s.box, box, room)) return false;
  const p = s.points;
  for (let i = 2; i < p.length; i += 2) if (hits(p[i - 2], p[i - 1], p[i], p[i + 1], box, room)) return true;
  return false;
}

/** How often `s` and `t` cross, not counting where they are nearer than `room` to one of the cards `shared`. */
export function crossings(s: Drawn, t: Drawn, shared: readonly Box[], room: number): number {
  if (!meet(s.box, t.box, 0)) return 0;
  const p = s.points, q = t.points;
  const [left, top, right, bottom] = t.box;
  let sum = 0;
  for (let i = 2; i < p.length; i += 2) {
    const ax = p[i - 2], ay = p[i - 1], bx = p[i], by = p[i + 1];
    if ((ax < left && bx < left) || (ax > right && bx > right) || (ay < top && by < top) || (ay > bottom && by > bottom)) continue;
    const dx = bx - ax, dy = by - ay;
    for (let k = 2; k < q.length; k += 2) {
      const cx = q[k - 2] - ax, cy = q[k - 1] - ay, ex = q[k] - ax, ey = q[k + 1] - ay;
      const u = dx * cy - dy * cx, v = dx * ey - dy * ex;
      if (u > 0 === v > 0) continue;
      const fx = ex - cx, fy = ey - cy;
      if (fy * cx - fx * cy > 0 === fx * (dy - cy) - fy * (dx - cx) > 0) continue;
      if (shared.length > 0) {
        const at = u / (u - v);
        const x = ax + cx + fx * at, y = ay + cy + fy * at;
        if (shared.some((b) => x > b[0] - room && x < b[2] + room && y > b[1] - room && y < b[3] + room)) continue;
      }
      sum++;
    }
  }
  return sum;
}

/** Lines closer than this look like one. */
const SAME_LINE = 3;

/** Whether more than half of the shorter of `s` and `t` runs on top of the other. */
export function coincide(s: Drawn, t: Drawn): boolean {
  if (!meet(s.box, t.box, SAME_LINE)) return false;
  const [short, long] = lengthOf(s) < lengthOf(t) ? [s, t] : [t, s];
  const p = short.points;
  let on = 0;
  for (let i = 2; i < p.length; i += 2) {
    const x = (p[i - 2] + p[i]) / 2, y = (p[i - 1] + p[i + 1]) / 2;
    if (isNear(x, y, long)) on += lengthAt(p, i);
  }
  return on > lengthOf(short) / 2;
}

/** The length of the piece of `p` that ends at `i`. */
function lengthAt(p: readonly number[], i: number): number {
  const dx = p[i] - p[i - 2], dy = p[i + 1] - p[i - 1];
  return Math.sqrt(dx * dx + dy * dy);
}

/** `drawn` measured along its way: its length, and the point `far` px along it with the direction across it there. */
export function measured({ points }: Drawn): { length: number; at(far: number): { p: Point; across: Point } } {
  const ends = [0];
  for (let i = 2; i < points.length; i += 2) ends.push(ends[ends.length - 1] + lengthAt(points, i));
  const point = (i: number): Point => ({ x: points[2 * i], y: points[2 * i + 1] });
  const at = (far: number) => {
    let i = 1;
    while (i < ends.length - 1 && ends[i] < far) i++;
    const [from, to, size] = [point(i - 1), point(i), ends[i] - ends[i - 1] || 1];
    return {
      p: mix(from, to, (far - ends[i - 1]) / size),
      across: { x: (from.y - to.y) / size, y: (to.x - from.x) / size },
    };
  };
  return { length: ends[ends.length - 1], at };
}

function lengthOf({ points }: Drawn): number {
  let sum = 0;
  for (let i = 2; i < points.length; i += 2) sum += lengthAt(points, i);
  return sum;
}

/** Whether `s` comes nearer than `SAME_LINE` to (`x`, `y`). */
function isNear(x: number, y: number, { points: p }: Drawn): boolean {
  for (let i = 2; i < p.length; i += 2) {
    const px = p[i - 2], py = p[i - 1];
    const dx = p[i] - px, dy = p[i + 1] - py;
    const size = dx * dx + dy * dy;
    const at = size === 0 ? 0 : Math.max(0, Math.min(1, ((x - px) * dx + (y - py) * dy) / size));
    const offX = x - px - at * dx, offY = y - py - at * dy;
    if (offX * offX + offY * offY < SAME_LINE * SAME_LINE) return true;
  }
  return false;
}
