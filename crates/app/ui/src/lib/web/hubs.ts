/**
 * Hubs unfolding and folding (#688 D13 to D17). Unfolding is an update like
 * any other, but for the hub, which stays. This remembers which cards made way
 * for it, and sends them back once it is folded.
 */
import { groupCardId, systemCardId, unknownCardId, type Point } from "../picture";
import type { WebMap } from "./cards";
import { findRoom } from "./chain";
import { wasFolded, type Remembered } from "./memory";
import { corner, foundSince, middle } from "./place";
import type { Sheet } from "./sheet";

/** Where a card stood before it made way, and where it went. Top-left corners. */
export interface Way {
  from: Point;
  to: Point;
}

/** What it takes to fold a hub again as if it had never been unfolded (D15). */
export interface UnfoldedHub {
  hub: number;
  /** Counts the updates that unfolded hubs: of two hubs, which was first, or whether both were at once. */
  turn: number;
  /** Where its folded card was, seen from the hub. */
  card: Point;
  /** The cards that came out from under it, sorted as the map's cards are. */
  out: string[];
  /** By card ID. Includes a folded card that found its place taken when its own hub was folded. */
  madeWay: Record<string, Way>;
  /** Whether the map is still as it was. If so, the old picture comes back whatever is wrong with it. */
  same: boolean;
}

const equal = (p: Point, q: Point) => p.x === q.x && p.y === q.y;
const plus = (p: Point, q: Point): Point => ({ x: p.x + q.x, y: p.y + q.y });
const minus = (p: Point, q: Point): Point => ({ x: p.x - q.x, y: p.y - q.y });

/** The cards that are under `hub`'s folded card, or would be if it were folded. */
function cardsUnder(map: WebMap, hub: number): string[] {
  const systems = new Set(map.dead_ends.filter((d) => d.hub === hub).flatMap((d) => d.systems));
  return [
    ...[...systems].sort((p, q) => p - q).map(systemCardId),
    ...map.unknowns.filter((u) => systems.has(u.system)).map(unknownCardId).sort(),
  ];
}

/** The hubs `map` has unfolded whose dead ends were under one card in `previous`, in order. */
function unfoldedNow(map: WebMap, previous: Remembered): number[] {
  return [...new Set(map.unfolded)].filter((hub) => wasFolded(previous, hub)).sort((p, q) => p - q);
}

/**
 * Whether the map isn't what it was in `previous`, going by its connections and
 * the cards `ids` it shows. What comes out from under a hub's card or goes
 * back under it is no change. A character who gives a folded dead end its own
 * card is one, as that card needs room.
 */
function hasChanged(previous: Remembered, map: WebMap, ids: readonly string[]): boolean {
  const connections = new Set(map.connections.map((c) => c.id));
  if (connections.size !== previous.connections.length) return true;
  if (previous.connections.some((c) => !connections.has(c.id))) return true;
  const folding = previous.unfolded.map((h) => h.hub).filter((hub) => !map.unfolded.includes(hub));
  const expected = new Set([...unfoldedNow(map, previous), ...folding]
    .flatMap((hub) => [groupCardId(hub), ...cardsUnder(map, hub)]));
  const now = new Set(ids);
  return ids.some((id) => !Object.hasOwn(previous.cards, id) && !expected.has(id)) ||
    Object.keys(previous.cards).some((id) => !now.has(id) && !expected.has(id));
}

/**
 * Puts the folded cards of hubs folded since `previous` back, and the cards
 * that had made way for them, on a sheet that has only the cards of `previous`
 * so far. Says how many tries it took, and which hubs are still unfolded.
 */
export function fold(
  s: Sheet, ids: readonly string[], map: WebMap, previous: Remembered,
): { tries: number; open: UnfoldedHub[] } {
  if (previous.unfolded.length === 0) return { tries: 0, open: [] };
  const index = new Map(ids.map((id, i) => [id, i]));
  const homes = new Set(map.homes.map(systemCardId));
  const changed = hasChanged(previous, map, ids);
  const known = new Map(foundSince(previous, map).map((f) => [f.unknown, f.system]));
  // Copies, as they are changed below.
  let open = previous.unfolded.map((h): UnfoldedHub => ({
    ...h,
    same: h.same && !changed,
    // An unknown system's card is the system's once that is known (D4).
    madeWay: Object.fromEntries(Object.entries(h.madeWay).map(([id, way]) => [known.get(id) ?? id, { ...way }])),
  }));
  let tries = 0;

  // The last one unfolded first, so that each finds the picture it left.
  for (const folded of [...open].reverse()) {
    const { hub, turn, madeWay } = folded;
    if (map.unfolded.includes(hub)) continue;
    open = open.filter((h) => h !== folded);
    // Hubs unfolded since: what these cards made way for may still be there.
    const later = open.filter((h) => h.turn >= turn);
    const under = cardsUnder(map, hub);
    for (const h of open) for (const id of under) delete h.madeWay[id];

    const ways = Object.entries(madeWay).filter(([id]) => index.has(id)).map(([id, way]) => ({ id, i: index.get(id)!, way }));
    // Only what nothing has moved since goes back, and never a home (R1).
    const back = ways.filter(({ id, i, way }) => isAt(s, i, way.to) && !homes.has(id));
    const gone = under.filter((id) => Object.hasOwn(previous.cards, id) && !index.has(id));
    const same = folded.same &&
      gone.length === folded.out.length && folded.out.every((id) => gone.includes(id)) &&
      ways.every((w) => back.includes(w) || nextWay(later, w.id, w.way));
    if (!same) for (const h of open) h.same = false;

    const [card, root] = [index.get(groupCardId(hub)), index.get(systemCardId(hub))];
    const has = card !== undefined && root !== undefined && s.on[root] === 1;
    const cardWay = has ? { i: card, at: plus(corner({ x: s.x[root], y: s.y[root] }), folded.card) } : null;
    tries += goBack(s, back, cardWay, same && later.length === 0);

    if (later.length === 0) continue;
    if (cardWay && !isAt(s, cardWay.i, cardWay.at)) {
      const to = corner({ x: s.x[cardWay.i], y: s.y[cardWay.i] });
      ways.push({ id: groupCardId(hub), i: cardWay.i, way: { from: cardWay.at, to } });
    }
    for (const { id, i, way } of ways) handOver(later, id, way, isAt(s, i, way.to));
    // The same for the folded card of a hub that was itself unfolded since.
    for (const h of later) {
      const way = madeWay[groupCardId(h.hub)];
      const at = index.get(systemCardId(h.hub));
      if (!way || at === undefined) continue;
      const wasAt = plus(corner({ x: s.x[at], y: s.y[at] }), h.card);
      if (equal(wasAt, way.to)) h.card = plus(h.card, minus(way.from, way.to));
    }
  }
  return { tries, open };
}

/** Whether card `i` has its top-left corner at `p`. */
const isAt = (s: Sheet, i: number, p: Point) => equal(corner({ x: s.x[i], y: s.y[i] }), p);

function put(s: Sheet, i: number, p: Point): void {
  s.on[i] = 1;
  ({ x: s.x[i], y: s.y[i] } = middle(p));
}

/**
 * Sends the cards `back`, and puts a folded card, `card`, where it was, or
 * else in free room beside its hub. If that would leave more faults than
 * staying, or cards on top of each other, all stay, unless the picture is to be
 * the old one `exactly` (D15). Says how many tries it took.
 */
function goBack(
  s: Sheet, back: readonly { i: number; way: Way }[], card: { i: number; at: Point } | null, exactly: boolean,
): number {
  let tries = 0;
  const all = (to: keyof Way) => { for (const { i, way } of back) put(s, i, way[to]); };
  const putCard = () => {
    if (!card) return;
    put(s, card.i, card.at);
    if (!exactly && s.overlaps(card.i)) tries += findRoom(s, card.i);
  };
  if (exactly || back.length === 0) {
    all("from");
    putCard();
    return tries;
  }

  putCard();
  const faults = s.faults();
  const stayed = s.copy();
  if (card) s.on[card.i] = 0;
  all("from");
  if (!back.some(({ i }) => s.overlaps(i))) {
    putCard();
    if (s.faults() <= faults) return tries;
  }
  s.restore(stayed);
  if (card) s.on[card.i] = 1;
  return tries;
}

/** What moved card `id` on from the end of `way`, if one of the hubs `later` did. */
function nextWay(later: readonly UnfoldedHub[], id: string, way: Way): Way | undefined {
  return later.map((h) => h.madeWay[id]).find((next) => next && equal(next.from, way.to));
}

/**
 * Of two hubs unfolded one after the other, the first is folded first: what
 * the second has moved on, or keeps from going back (`isLeft`), goes back all
 * the way once that one is folded, too.
 */
function handOver(later: readonly UnfoldedHub[], id: string, way: Way, isLeft: boolean): void {
  const next = nextWay(later, id, way);
  if (next) next.from = way.from;
  else if (isLeft) later[0].madeWay[id] = way;
}

/**
 * What to remember of the hubs `map` has unfolded since `previous`. `madeWay`
 * says which cards that was, for all of them together.
 */
export function unfold(
  previous: Remembered, map: WebMap, ids: readonly string[], madeWay: Record<string, Way>,
): UnfoldedHub[] {
  const turn = Math.max(0, ...previous.unfolded.map((h) => h.turn)) + 1;
  return unfoldedNow(map, previous).map((hub, n) => ({
    hub,
    turn,
    card: minus(previous.cards[groupCardId(hub)], previous.cards[systemCardId(hub)]),
    out: cardsUnder(map, hub).filter((id) => !Object.hasOwn(previous.cards, id)),
    madeWay: n === 0 ? madeWay : {},
    same: !hasChanged(previous, map, ids),
  }));
}
