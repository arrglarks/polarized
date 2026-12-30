/** Leads a line around the corners of cards that no curve gets past (#688 D18). */
import type { Curve, LineRoute, Point } from "../picture";
import { hits, mix, type Box } from "./stroke";

/** What a corner costs, in px of way. */
const CORNER = 12;

export interface Space {
  /** What the way must stay clear of, and by how many px. */
  cards: readonly Box[];
  room: number;
  /** How far off a card's corner it turns. */
  out: number;
  /** What going straight from one point to another costs besides its length, in px. */
  toll: (from: Point, to: Point) => number;
}

/**
 * The cheapest way from `from` to `to` around the corners of cards, as the
 * points it goes through. `null` if there is none.
 */
export function wayAround(from: Point, to: Point, space: Space): Point[] | null {
  const { cards, room } = space;
  // Only the cards that turn out to be in the way count, which are few.
  const known: Box[] = [];
  for (;;) {
    const way = cheapest(from, to, { ...space, cards: known });
    if (way === null) return null;
    const more = cards.filter((c) =>
      !known.includes(c) && way.some((q, i) => i > 0 && hits(way[i - 1].x, way[i - 1].y, q.x, q.y, c, room)));
    if (more.length === 0) return way;
    known.push(...more);
  }
}

/** Dijkstra's algorithm over the corners. */
function cheapest(from: Point, to: Point, { cards, room, out, toll }: Space): Point[] | null {
  const corners = cards.flatMap(([left, top, right, bottom]): Point[] => [
    { x: left - out, y: top - out }, { x: right + out, y: top - out },
    { x: left - out, y: bottom + out }, { x: right + out, y: bottom + out },
  ]);
  const spots = [from, to, ...corners];
  const far = spots.map(() => Infinity);
  const via = spots.map(() => -1);
  const done = spots.map(() => false);
  far[0] = 0;
  for (;;) {
    let i = -1;
    for (let k = 0; k < spots.length; k++) if (!done[k] && far[k] < (i < 0 ? Infinity : far[i])) i = k;
    if (i < 0) return null;
    if (i === 1) break;
    done[i] = true;
    const p = spots[i];
    spots.forEach((q, k) => {
      if (done[k]) return;
      const [dx, dy] = [q.x - p.x, q.y - p.y];
      const way = far[i] + Math.sqrt(dx * dx + dy * dy) + CORNER;
      if (way >= far[k] || cards.some((c) => hits(p.x, p.y, q.x, q.y, c, room))) return;
      const all = way + toll(p, q);
      if (all < far[k]) [far[k], via[k]] = [all, i];
    });
  }
  const way: Point[] = [];
  for (let i = 1; i >= 0; i = via[i]) way.unshift(spots[i]);
  return way;
}

/** The line along `way`, with its corners rounded from at most `cut` px before each. */
export function roundedOff(way: readonly Point[], cut: number): LineRoute {
  const curves: Curve[] = [];
  let at = way[0];
  const straightTo = (to: Point) => {
    if (to.x === at.x && to.y === at.y) return;
    curves.push({ c1: mix(at, to, 1 / 3), c2: mix(at, to, 2 / 3), to });
    at = to;
  };
  for (let i = 1; i < way.length - 1; i++) {
    const corner = way[i];
    const [before, after] = [way[i - 1], way[i + 1]].map((p) => {
      const [dx, dy] = [p.x - corner.x, p.y - corner.y];
      return mix(corner, p, Math.min(0.5, cut / Math.sqrt(dx * dx + dy * dy)));
    });
    straightTo(before);
    curves.push({ c1: mix(before, corner, 2 / 3), c2: mix(after, corner, 2 / 3), to: after });
    at = after;
  }
  straightTo(way[way.length - 1]);
  return { from: way[0], curves };
}
