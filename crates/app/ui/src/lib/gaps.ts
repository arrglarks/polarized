/**
 * Where two of the web's lines cross, the less important one has a gap (#688
 * D20). Which one that is depends on the picked route and on what is
 * outlined, so this is worked out where lines are drawn, on every frame while
 * they move (D38). Picking a route doesn't arrange the map again.
 */
import type { LineRoute, PictureLine } from "./picture";
import { partOf, spotOn } from "./web/stroke";

/** What about a line decides which of two has the gap, and how wide it is. */
export interface LineLook {
  /** As its edge's type in `flow.ts`. */
  type: "connection" | "unknown" | "deadEnds";
  /** On the picked route, or outlined. */
  highlighted: boolean;
  imported: boolean;
  collapsed: boolean;
  /** How wide it is drawn, in px. */
  width: number;
}

/** What is left free on both sides of the line on top, in px. */
const FREE = 5;
/** Most a gap reaches to each side of the crossing, where lines cross at a slant. */
const MOST = 22;
/** What is shorter than this between two gaps, or a gap and a card, isn't drawn. */
const CRUMB = 4;
/** Pieces a line is cut into to find its crossings: about this long, in px, and at most so many a curve. */
const PIECE = 16;
const PIECES = 24;

/**
 * The parts to draw of each of `lines` that has a gap, by its ID, from its
 * source to its target. The others aren't in it: they are drawn whole. Two
 * lines of the same card have no gap where they cross.
 */
export function gapsIn(
  lines: readonly Pick<PictureLine, "id" | "source" | "target" | "route">[],
  lookOf: (id: string) => LineLook,
): Map<string, LineRoute[]> {
  const traces = lines.map(({ route }) => traceOf(route));
  const looks = lines.map(({ id }) => lookOf(id));
  /** From where to where each line has a gap, in px from its start. */
  const gaps = lines.map((): [from: number, to: number][] => []);
  for (let i = 0; i < lines.length; i++) {
    for (let k = 0; k < i; k++) {
      if (!meet(traces[i], traces[k])) continue;
      const [p, q] = [lines[i], lines[k]];
      if (p.source === q.source || p.source === q.target || p.target === q.source || p.target === q.target) continue;
      const more = importance(looks[i]) - importance(looks[k]);
      // Between two equally important lines it is always the same.
      const [over, under] = more > 0 || (more === 0 && p.id > q.id) ? [i, k] : [k, i];
      const half = looks[over].width / 2 + FREE;
      eachCrossing(traces[under], traces[over], (at, sine) => {
        const reach = Math.min(MOST, half / sine);
        gaps[under].push([at - reach, at + reach]);
      });
    }
  }
  return new Map(lines.flatMap(({ id, route }, i) =>
    (gaps[i].length > 0 ? [[id, partsBetween(route, traces[i], gaps[i])] as const] : [])));
}

/** The higher, the more important (D20). */
function importance({ type, highlighted, imported, collapsed }: LineLook): number {
  if (highlighted) return 4;
  if (collapsed) return 0;
  if (imported || type === "deadEnds") return 1;
  return type === "unknown" ? 2 : 3;
}

/** A line's route cut into straight pieces. */
interface Trace {
  x: number[];
  y: number[];
  /** Where on the route each point is, as `spotOn` takes it, and how many px from its start. */
  at: number[];
  far: number[];
  left: number;
  top: number;
  right: number;
  bottom: number;
}

function traceOf(route: LineRoute): Trace {
  const { from, curves } = route;
  const t: Trace = { x: [], y: [], at: [], far: [], left: from.x, top: from.y, right: from.x, bottom: from.y };
  const add = (x: number, y: number, at: number) => {
    const n = t.x.length;
    t.far.push(n === 0 ? 0 : t.far[n - 1] + Math.hypot(x - t.x[n - 1], y - t.y[n - 1]));
    t.x.push(x);
    t.y.push(y);
    t.at.push(at);
    if (x < t.left) t.left = x;
    if (x > t.right) t.right = x;
    if (y < t.top) t.top = y;
    if (y > t.bottom) t.bottom = y;
  };
  add(from.x, from.y, 0);
  let p = from;
  curves.forEach(({ c1, c2, to }, i) => {
    const size = Math.hypot(c1.x - p.x, c1.y - p.y) + Math.hypot(c2.x - c1.x, c2.y - c1.y) + Math.hypot(to.x - c2.x, to.y - c2.y);
    const pieces = Math.max(1, Math.min(PIECES, Math.ceil(size / PIECE)));
    for (let k = 1; k < pieces; k++) {
      const { x, y } = spotOn(route, i + k / pieces);
      add(x, y, i + k / pieces);
    }
    add(to.x, to.y, i + 1);
    p = to;
  });
  return t;
}

function meet(a: Trace, b: Trace): boolean {
  return a.left <= b.right && b.left <= a.right && a.top <= b.bottom && b.top <= a.bottom;
}

/** Calls `found` for each crossing of `a` and `b`: how far along `a` it is, and the sine of the angle between them. */
function eachCrossing(a: Trace, b: Trace, found: (at: number, sine: number) => void): void {
  for (let i = 1; i < a.x.length; i++) {
    const px = a.x[i - 1], py = a.y[i - 1], qx = a.x[i], qy = a.y[i];
    if ((px < b.left && qx < b.left) || (px > b.right && qx > b.right)) continue;
    if ((py < b.top && qy < b.top) || (py > b.bottom && qy > b.bottom)) continue;
    const ux = qx - px, uy = qy - py;
    for (let k = 1; k < b.x.length; k++) {
      const rx = b.x[k - 1] - px, ry = b.y[k - 1] - py;
      const vx = b.x[k] - b.x[k - 1], vy = b.y[k] - b.y[k - 1];
      const cross = ux * vy - uy * vx;
      if (cross === 0) continue;
      const t = (rx * vy - ry * vx) / cross, s = (rx * uy - ry * ux) / cross;
      // A crossing where two pieces join is found once.
      if (t < 0 || t >= 1 || s < 0 || s >= 1) continue;
      const size = Math.hypot(ux, uy);
      found(a.far[i - 1] + t * size, Math.abs(cross) / (size * Math.hypot(vx, vy)));
    }
  }
}

/** What is left of `route` without `gaps`. */
function partsBetween(route: LineRoute, trace: Trace, gaps: [from: number, to: number][]): LineRoute[] {
  const end = trace.far[trace.far.length - 1];
  const parts: LineRoute[] = [];
  let start = 0;
  for (const [from, to] of [...gaps].sort((p, q) => p[0] - q[0]).concat([[end, end]])) {
    if (from - start >= CRUMB) parts.push(partOf(route, placeOf(trace, start), placeOf(trace, from)));
    start = Math.max(start, to);
  }
  return parts;
}

/** The place on the route `far` px from its start. */
function placeOf({ at, far }: Trace, px: number): number {
  let i = 1;
  while (i < far.length - 1 && far[i] < px) i++;
  const size = far[i] - far[i - 1];
  const t = size === 0 ? 0 : Math.min(1, (px - far[i - 1]) / size);
  return at[i - 1] + (at[i] - at[i - 1]) * t;
}
