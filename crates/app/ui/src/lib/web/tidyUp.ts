/**
 * What a tidy up adds to drawing the map from scratch (GLOSSARY "Tidy up",
 * #688 D46, D47): which way round the new picture is, and whether it is better
 * than the one there is.
 */
import type { PictureLine, Point } from "../picture";
import type { Chain } from "./cards";
import { faultsOf } from "./lines";
import type { Places } from "./stack";

/** The ways to mirror a chain: as it is, left to right, top to bottom, and both. */
const FLIPS = [[1, 1], [-1, 1], [1, -1], [-1, -1]] as const;

/**
 * `places`, drawn from scratch, with every chain mirrored the way that leaves
 * its cards nearest to where they were `before` (D46). Each is mirrored within
 * the room it has, so that the chains keep their order (D7), and single
 * systems theirs (D12).
 */
export function mirrored(chains: readonly Chain[], places: Places, before: Places): Places {
  const out = { ...places };
  for (const { cards, home } of chains) {
    const both = cards.filter((id) => Object.hasOwn(before, id));
    if (both.length < 2) continue;
    const at = cards.map((id) => places[id]);
    const [left, right] = [Math.min(...at.map((p) => p.x)), Math.max(...at.map((p) => p.x))];
    const [top, bottom] = [Math.min(...at.map((p) => p.y)), Math.max(...at.map((p) => p.y))];
    const flipped = FLIPS.map(([x, y]) => (p: Point): Point =>
      ({ x: x === 1 ? p.x : left + right - p.x, y: y === 1 ? p.y : top + bottom - p.y }));

    // The view holds a home still (D42), so that is what a member sees the others move by.
    const held = home !== null && both.includes(home) ? [home] : both;
    const [was, is] = [middle(held.map((id) => before[id])), middle(held.map((id) => places[id]))];
    const far = flipped.map((flip) => {
      const anchor = flip(is);
      return both.reduce((sum, id) => {
        const p = flip(places[id]);
        const dx = p.x - anchor.x - before[id].x + was.x, dy = p.y - anchor.y - before[id].y + was.y;
        return sum + Math.sqrt(dx * dx + dy * dy);
      }, 0);
    });
    const nearest = flipped[far.indexOf(Math.min(...far))];
    for (const id of cards) out[id] = nearest(places[id]);
  }
  return out;
}

interface Drawing {
  cards: Places;
  lines: readonly PictureLine[];
}

/**
 * Whether `anew` takes the place of `kept`, which shows the same map: not if
 * it is the same picture, or has more faults with lines as drawn (D47).
 */
export function isBetter(anew: Drawing, kept: Drawing): boolean {
  const same = Object.entries(anew.cards).every(([id, { x, y }]) => kept.cards[id].x === x && kept.cards[id].y === y);
  return !same && faultsOf(anew.lines, anew.cards) <= faultsOf(kept.lines, kept.cards);
}

function middle(at: readonly Point[]): Point {
  const sum = (axis: "x" | "y") => at.reduce((s, p) => s + p[axis], 0) / at.length;
  return { x: sum("x"), y: sum("y") };
}
