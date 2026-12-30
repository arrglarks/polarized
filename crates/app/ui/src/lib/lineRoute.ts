/**
 * What can be done with a line's route (`LineRoute`) while a line moves:
 * bend it into another, shift it with its cards, draw only part of it.
 * Every result is a route of cubic curves again.
 */
import type { Curve, LineRoute, Point } from "./picture";

/** `p` and `q`, `t` of the way from one to the other. */
export function between(p: Point, q: Point, t: number): Point {
  return { x: p.x + (q.x - p.x) * t, y: p.y + (q.y - p.y) * t };
}

export function distance(p: Point, q: Point): number {
  return Math.hypot(p.x - q.x, p.y - q.y);
}

/** The straight route from `p` to `q`. */
export function straight(p: Point, q: Point): LineRoute {
  return { from: p, curves: [{ c1: between(p, q, 1 / 3), c2: between(p, q, 2 / 3), to: q }] };
}

/** `route` from its other end. */
export function reversed({ from, curves }: LineRoute): LineRoute {
  const starts = [from, ...curves.map((c) => c.to)];
  return {
    from: starts[curves.length],
    curves: curves.map(({ c1, c2 }, i) => ({ c1: c2, c2: c1, to: starts[i] })).reverse(),
  };
}

/** The spot `t` of the way through the curve `c` from `from`. */
function spot(from: Point, { c1, c2, to }: Curve, t: number): Point {
  const u = 1 - t;
  const [a, b, c, d] = [u * u * u, 3 * u * u * t, 3 * u * t * t, t * t * t];
  return {
    x: a * from.x + b * c1.x + c * c2.x + d * to.x,
    y: a * from.y + b * c1.y + c * c2.y + d * to.y,
  };
}

/** Steps a curve is measured in. */
const STEPS = 8;

/** How far along `route` each of its curves ends, from 0 to 1. The last is 1. */
function ends({ from, curves }: LineRoute): number[] {
  if (curves.length === 1) return [1];
  let at = from;
  let sum = 0;
  const lengths = curves.map((curve) => {
    let last = at;
    for (let i = 1; i <= STEPS; i++) {
      const next = spot(at, curve, i / STEPS);
      sum += distance(last, next);
      last = next;
    }
    at = curve.to;
    return sum;
  });
  return lengths.map((l, i) => (i === curves.length - 1 ? 1 : sum === 0 ? (i + 1) / curves.length : l / sum));
}

/** The curve from `from` cut in two at `t`: the first part, and the rest from its end. */
function split(from: Point, { c1, c2, to }: Curve, t: number): [Curve, Curve] {
  const [a, b, c] = [between(from, c1, t), between(c1, c2, t), between(c2, to, t)];
  const [d, e] = [between(a, b, t), between(b, c, t)];
  const at = between(d, e, t);
  return [
    { c1: a, c2: d, to: at },
    { c1: e, c2: c, to },
  ];
}

/** `route`, whose curves end at `own`, the same but also cut at each of `cuts`. */
function cutAt({ from, curves }: LineRoute, own: number[], cuts: readonly number[]): LineRoute {
  const out: Curve[] = [];
  let at = from;
  let start = 0;
  curves.forEach((curve, i) => {
    let rest = curve;
    for (const cut of cuts) {
      if (cut <= start || cut >= own[i]) continue;
      const [first, second] = split(at, rest, (cut - start) / (own[i] - start));
      out.push(first);
      [at, start, rest] = [first.to, cut, second];
    }
    out.push(rest);
    [at, start] = [curve.to, own[i]];
  });
  return { from, curves: out };
}

/** The first `part` (0 to 1) of `route`. */
export function firstPart(route: LineRoute, part: number): LineRoute {
  if (part >= 1) return route;
  if (part <= 0) {
    const { from } = route;
    return { from, curves: [{ c1: from, c2: from, to: from }] };
  }
  const own = ends(route);
  const { from, curves } = cutAt(route, own, [part]);
  const whole = own.filter((end) => end < part).length;
  return { from, curves: curves.slice(0, whole + 1) };
}

/** `route` with its start moved by `by`, its end by `endBy`, and what is
 * between by something in between. */
export function shifted(route: LineRoute, by: Point, endBy: Point): LineRoute {
  const own = ends(route);
  const shift = (p: Point, f: number) => {
    const d = between(by, endBy, f);
    return { x: p.x + d.x, y: p.y + d.y };
  };
  return {
    from: shift(route.from, 0),
    curves: route.curves.map(({ c1, c2, to }, i) => {
      const start = i === 0 ? 0 : own[i - 1];
      const step = (own[i] - start) / 3;
      return { c1: shift(c1, start + step), c2: shift(c2, start + 2 * step), to: shift(to, own[i]) };
    }),
  };
}

/** `p` and `q`, each also cut where the other's curves end, so that both
 * have as many. */
export function alike(p: LineRoute, q: LineRoute): [LineRoute, LineRoute] {
  if (p.curves.length === 1 && q.curves.length === 1) return [p, q];
  const [endsP, endsQ] = [ends(p), ends(q)];
  return [cutAt(p, endsP, endsQ), cutAt(q, endsQ, endsP)];
}

/** The bend from route `p` into route `q`, by how far it is (0 to 1). Each
 * point moves straight, so the line's ends stay on its cards. */
export function bend(p: LineRoute, q: LineRoute): (t: number) => LineRoute {
  const [a, b] = alike(p, q);
  return (t) =>
    t <= 0
      ? p
      : t >= 1
        ? q
        : {
            from: between(a.from, b.from, t),
            curves: a.curves.map((c, i) => ({
              c1: between(c.c1, b.curves[i].c1, t),
              c2: between(c.c2, b.curves[i].c2, t),
              to: between(c.to, b.curves[i].to, t),
            })),
          };
}

/** Points along `route`, `perCurve` for each of its curves and its start. */
export function pointsOn({ from, curves }: LineRoute, perCurve: number): Point[] {
  const points = [from];
  let at = from;
  for (const curve of curves) {
    for (let i = 1; i <= perCurve; i++) points.push(spot(at, curve, i / perCurve));
    at = curve.to;
  }
  return points;
}
