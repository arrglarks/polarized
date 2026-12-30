/** The picture that follows an earlier one: few cards move (#688 D1, R1 to R4). */
import { systemCardId } from "../picture";
import { systemOf, type Chain, type WebMap } from "./cards";
import { fold, unfold, type UnfoldedHub, type Way } from "./hubs";
import { hasNewLine, placeBefore, wasFolded, type Remembered } from "./memory";
import { corner, foundOut, middle, placeNew } from "./place";
import { settle } from "./settle";
import { Sheet } from "./sheet";
import type { Places } from "./stack";

/** Most tries for an update (D3), and what of that finding places for what is new may take. */
const MOST_TRIES = 150_000;
const TO_PLACE = 28_000;
/** More than undoing any number of faults is worth: no card ever moves onto another (R7, D8). */
const NEVER = 1e6;

export interface Updated {
  cards: Places;
  /** Where each new card was put before any other card moved. */
  placed: Places;
  tries: number;
  unfolded: UnfoldedHub[];
}

/** `map`, with its `chains`, as it follows from `previous`. */
export function update(previous: Remembered, map: WebMap, chains: readonly Chain[]): Updated {
  const ids = chains.flatMap((c) => c.cards);
  const s = new Sheet({ cards: ids, lines: chains.flatMap((c) => c.lines) });
  s.clash = NEVER;
  const was = ids.flatMap((id, i) => (Object.hasOwn(previous.cards, id) ? [i] : []));
  for (const i of was) {
    const at = middle(previous.cards[ids[i]]);
    [s.x[i], s.y[i], s.on[i]] = [at.x, at.y, 1];
  }
  const places = () => Object.fromEntries(ids.map((id, i) => [id, corner({ x: s.x[i], y: s.y[i] })]));

  const { tries: folding, open } = fold(s, ids, map, previous);
  const { tries: placing, fixed } = placeNew(s, ids, chains, map, previous, TO_PLACE - folding);
  let tries = folding + placing;
  const placed = Object.fromEntries(Object.entries(places()).filter(([id]) => !Object.hasOwn(previous.cards, id)));

  const before = places();
  if (hasNewLine(previous, map, ids)) {
    const homes = new Set(map.homes.map(String));
    const hubs = new Set(map.dead_ends.filter((d) => map.unfolded.includes(d.hub)).map((d) => systemCardId(d.hub)));
    // Single systems keep to their rows, and what a split has left nearer
    // to another chain than it may be placed stays where it is. So does a hub
    // for as long as it is unfolded (D14).
    const stays = (id: string, i: number) =>
      homes.has(id) || hubs.has(id) || fixed.has(i) || s.near[i].length === 0 || s.overlaps(i);
    const loose = ids.flatMap((id, i) => (stays(id, i) ? [] : [i]));
    tries += settle(s, loose, was, MOST_TRIES - tries);
  }
  const cards = places();
  const madeWay = Object.fromEntries(was.map((i) => ids[i])
    .filter((id) => cards[id].x !== before[id].x || cards[id].y !== before[id].y)
    .map((id): [string, Way] => [id, { from: before[id], to: cards[id] }]));
  return { cards, placed, tries, unfolded: [...open, ...unfold(previous, map, ids, madeWay)] };
}

/**
 * Whether so much has changed that the map is drawn from scratch: after being
 * `away`, if fewer than half of the systems shown were in `previous` (D32),
 * and otherwise only if none was, as there is nothing to go on from. A system that goes back
 * to a remembered place, comes out from under a folded card or was an unknown
 * system there, was: the update knows where to put it.
 */
export function isAnother(previous: Remembered, map: WebMap, chains: readonly Chain[], away: boolean): boolean {
  const unfolded = map.dead_ends.flatMap((d) => (wasFolded(previous, d.hub) ? d.systems.map(systemCardId) : []));
  const there = new Set([...unfolded, ...foundOut(map, previous).map(([, system]) => system)]);
  const systems = chains.flatMap((c) => c.cards).filter((id) => systemOf(id) !== null);
  const known = systems.filter((id) =>
    Object.hasOwn(previous.cards, id) || there.has(id) || placeBefore(previous, map, id) !== null);
  return known.length === 0 || (away && known.length < systems.length / 2);
}
