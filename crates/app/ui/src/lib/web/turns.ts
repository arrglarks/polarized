/**
 * The directions in which lines leave a card (#688 D18). Turns are measured
 * in eighths of a full one, from 0 (to the right) to 8, clockwise on the map.
 * `Math.atan2` and its like may differ between engines (D2), so what is used
 * here is only close to them: within a quarter of a degree.
 */
import type { Point } from "../picture";

/** How much a slope from 0 to 1 is off from the turn it stands for. */
const BULGE = 0.3476;
/** How far a line may leave a card off the straight direction: 43°. */
const MOST = 0.95;
/** Goes at spreading lines around a card. */
const ROUNDS = 30;

/** The direction of (`x`, `y`). */
export function turnOf(x: number, y: number): number {
  const [across, down] = [Math.abs(x), Math.abs(y)];
  if (across === 0 && down === 0) return 0;
  const steep = down > across;
  const slope = steep ? across / down : down / across;
  const eighth = slope * (1 + BULGE - BULGE * slope);
  let turn = steep ? 2 - eighth : eighth;
  if (x < 0) turn = 4 - turn;
  return y < 0 ? 8 - turn : turn;
}

/** One px in the direction `turn`: the inverse of `turnOf`. */
export function towards(turn: number): Point {
  let rest = turn - 8 * Math.floor(turn / 8);
  const up = rest > 4;
  if (up) rest = 8 - rest;
  const left = rest > 2;
  if (left) rest = 4 - rest;
  const steep = rest > 1;
  if (steep) rest = 2 - rest;
  const slope = (1 + BULGE - Math.sqrt((1 + BULGE) * (1 + BULGE) - 4 * BULGE * rest)) / (2 * BULGE);
  const long = 1 / Math.sqrt(1 + slope * slope);
  const [x, y] = steep ? [slope * long, long] : [long, slope * long];
  return { x: left ? -x : x, y: up ? -y : y };
}

/**
 * The directions in which the lines from `middle` to each of `others` leave:
 * spread around the card, so that a chain runs through it in one sweep and a
 * loop comes out round.
 */
export function leaving(middle: Point, others: readonly Point[]): Point[] {
  const rays = others.map((p, i) => {
    const straight = turnOf(p.x - middle.x, p.y - middle.y);
    return { i, straight, now: straight };
  }).sort((p, q) => p.straight - q.straight || p.i - q.i);
  const n = rays.length;
  // Two lines want to be opposite each other, more of them a bit less than evenly spread.
  const want = n === 2 ? 4 : (0.8 * 8) / n;
  for (let round = 0; n > 1 && round < ROUNDS; round++) {
    for (let k = 0; k < n; k++) {
      const [ray, next] = [rays[k], rays[(k + 1) % n]];
      const gap = next.now - ray.now + (k === n - 1 ? 8 : 0);
      if (gap >= want) continue;
      ray.now -= (want - gap) / 4;
      next.now += (want - gap) / 4;
    }
    for (const r of rays) r.now = Math.max(r.straight - MOST, Math.min(r.straight + MOST, r.now));
  }
  const out: Point[] = [];
  for (const r of rays) out[r.i] = towards(r.now);
  return out;
}
