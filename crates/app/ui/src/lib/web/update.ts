/** The picture that follows an earlier one: few cards move (#688 D1, R1 to R4). */
import { middleOf, systemCardId } from "../picture";
import { systemOf, type Chain, type WebMap } from "./cards";
import { fold, unfold, type UnfoldedHub, type Way } from "./hubs";
import { join } from "./join";
import { hasNewLine, wasFolded, type Remembered } from "./memory";
import { corner, foundSince, placeAsBefore, placeNew } from "./place";
import { settle } from "./settle";
import { Sheet } from "./sheet";
import type { Places } from "./stack";

/** Most tries for an update (D3), and what of that moving whole chains and finding places for what is new may take. */
const MOST_TRIES = 150_000;
const TO_JOIN = 28_000;
const TO_PLACE = 28_000;
/** More than undoing any number of faults is worth: no card ever moves onto another (R7, D8). */
const NEVER = 1e6;

export interface Updated {
  cards: Places;
  /** Where each new card, and each of a chain that moved to its new connection, was put before any other card moved. */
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
    const at = middleOf(previous.cards[ids[i]]);
    [s.x[i], s.y[i], s.on[i]] = [at.x, at.y, 1];
  }
  const places = () => Object.fromEntries(ids.map((id, i) => [id, corner({ x: s.x[i], y: s.y[i] })]));

  const { tries: folding, open } = fold(s, ids, map, previous);
  const given = placeAsBefore(s, ids, map, previous);
  const joined = join(s, ids, chains, map, previous, given, TO_JOIN);
  let tries = folding + joined.tries + placeNew(s, ids, chains, TO_PLACE - folding);
  const wasPut = (id: string, i: number) => !Object.hasOwn(previous.cards, id) || joined.moved.has(i);
  const all = places();
  const placed = Object.fromEntries(ids.flatMap((id, i) => (wasPut(id, i) ? [[id, all[id]]] : [])));

  // A chain still in a fault is rearranged on, not in anybody's way.
  const there = was.filter((i) => !joined.inFault.has(i));
  if (hasNewLine(previous, map, ids)) {
    const homes = new Set(map.homes.map(systemCardId));
    const hubs = new Set(map.dead_ends.filter((d) => map.unfolded.includes(d.hub)).map((d) => systemCardId(d.hub)));
    // A chain that moved counts as there like any other, in its new place. If
    // it is still in a fault it may be rearranged on, as if it were new.
    const fixed = new Set([...given, ...joined.fixed].filter((i) => !joined.inFault.has(i)));
    // Single systems keep to their rows, and what a split has left nearer
    // to another chain than it may be placed stays where it is. So does a hub
    // for as long as it is unfolded (D14).
    const stays = (id: string, i: number) =>
      homes.has(id) || hubs.has(id) || fixed.has(i) || s.near[i].length === 0 || s.overlaps(i);
    const loose = ids.flatMap((id, i) => (stays(id, i) ? [] : [i]));
    tries += settle(s, loose, there, MOST_TRIES - tries);
  }
  const cards = places();
  const madeWay = Object.fromEntries(there.map((i) => ids[i])
    .filter((id) => cards[id].x !== all[id].x || cards[id].y !== all[id].y)
    .map((id): [string, Way] => [id, { from: all[id], to: cards[id] }]));
  return { cards, placed, tries, unfolded: [...open, ...unfold(previous, map, ids, madeWay)] };
}

/**
 * Whether so much has changed that the map is drawn from scratch: after being
 * `away`, if fewer than half of the systems shown were in `previous` (D32),
 * and otherwise only if none was, as there is nothing to go on from. A system
 * that comes out from under a folded card or was an unknown system there, was:
 * the update knows where to put it. So was one whose place is remembered, or a
 * start on which most chains are still hidden would lead to a drawing from
 * scratch once they show (#745 D45). For the same reason a map that shows
 * nothing is no other map: its chains may all be hidden.
 */
export function isAnother(previous: Remembered, map: WebMap, chains: readonly Chain[], away: boolean): boolean {
  const unfolded = map.dead_ends.flatMap((d) => (wasFolded(previous, d.hub) ? d.systems.map(systemCardId) : []));
  const there = new Set([...unfolded, ...foundSince(previous, map).map((f) => f.system)]);
  const systems = chains.flatMap((c) => c.cards).filter((id) => systemOf(id) !== null);
  const known = systems.filter((id) =>
    Object.hasOwn(previous.cards, id) || there.has(id) || Object.hasOwn(previous.removed.cards, id));
  return systems.length > 0 && (known.length === 0 || (away && known.length < systems.length / 2));
}
