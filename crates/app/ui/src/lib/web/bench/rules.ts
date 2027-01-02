/**
 * Checks a picture against the rules of #688. It works out what the map shows
 * with the app's own code, and shares nothing with the web but the picture.
 * "Before" an update is the previous picture with the new cards, and the chains
 * that moved to their new connection, where they were first put (`Picture.placed`).
 */
import type { MapView } from "../../bindings";
import { folded } from "../../folding";
import { CARD, groupCardId, LINE_ENDS, signatureSpot, unknownCardId, type LineRoute, type Point } from "../../picture";
import type { Picture, WebMap, Written } from "../web";
import { HEIGHT, SIGNATURE_HEIGHT } from "./labels";
import { deadEnds, pairOf, type Shape } from "./model";
import { score, type Box, type Card, type Drawing, type Label, type Line } from "./score";

/** What the app passes to the web for `s`. */
export function webMapOf(s: Shape): WebMap {
  return {
    homes: s.homes,
    systems: s.systems.map((id) => ({ id })),
    connections: s.connections.map((c) => ({ ...c, a_wormhole: { sig_id: c.a_sig ?? null }, b_wormhole: { sig_id: null } })),
    unknowns: s.unknowns,
    dead_ends: [...deadEnds(s)].map(([hub, systems]) => ({ hub, systems })),
    unfolded: s.unfolded,
  };
}

/** The same map with everything but the home list, whose order counts, listed in another order. */
export function inAnotherOrder(map: WebMap): WebMap {
  return {
    ...map,
    systems: [...map.systems].reverse(),
    connections: [...map.connections].reverse().map((c) => (
      { ...c, a: c.b, b: c.a, a_wormhole: c.b_wormhole, b_wormhole: c.a_wormhole })),
    unknowns: [...map.unknowns].reverse(),
    dead_ends: [...map.dead_ends].reverse().map((d) => ({ ...d, systems: [...d.systems].reverse() })),
    unfolded: [...map.unfolded].reverse(),
  };
}

/** `map` as `picture` has it, with straight lines between the cards' middles. */
export function drawingOf(map: WebMap, picture: Picture): Drawing {
  const { view, groups } = folded(map as unknown as MapView, new Set(map.unfolded));
  const ends = [
    ...view.connections.map((c) => [c.id, String(c.a), String(c.b)]),
    ...groups.map((g) => [groupCardId(g.hub), String(g.hub), groupCardId(g.hub)]),
    ...view.unknowns.map((u) => [unknownCardId(u), String(u.system), unknownCardId(u)]),
  ];
  const ids = [
    ...view.systems.map((s) => String(s.id)),
    ...groups.map((g) => groupCardId(g.hub)),
    ...view.unknowns.map(unknownCardId),
  ];
  const placed = Object.keys(picture.cards);
  if (ids.length !== placed.length || ids.some((id) => !(id in picture.cards))) {
    throw new Error(`the map shows ${[...ids].sort()}, the picture ${placed.sort()}`);
  }
  const middle = (id: string) => ({
    x: picture.cards[id].x + CARD.width / 2,
    y: picture.cards[id].y + CARD.height / 2,
  });
  return {
    cards: ids.map((id): Card => ({ id, ...picture.cards[id], ...CARD })),
    lines: ends.map(([id, source, target]): Line => ({
      id, source, target, points: [middle(source), middle(target)],
    })),
    labels: [],
    signatures: [],
  };
}

/** Pieces each curve of a line is cut into to check it: under half a pixel off, however it bends. */
const PIECES = 48;

/** `route` as drawn, cut into straight pieces. */
export function flattened({ from, curves }: LineRoute): Point[] {
  const points = [from];
  for (const { c1, c2, to } of curves) {
    const start = points.at(-1)!;
    for (let i = 1; i <= PIECES; i++) {
      const [t, u] = [i / PIECES, 1 - i / PIECES];
      const at = (axis: "x" | "y") =>
        u ** 3 * start[axis] + 3 * u * u * t * c1[axis] + 3 * u * t * t * c2[axis] + t ** 3 * to[axis];
      points.push({ x: at("x"), y: at("y") });
    }
  }
  return points;
}

/** The box with its middle at `x`, `y`. */
function boxAround({ x, y }: Point, width: number, height: number): Box {
  return [x - width / 2, y - height / 2, x + width / 2, y + height / 2];
}

/**
 * `map` as `picture` has it, with its lines as drawn, and its labels and
 * signatures if their widths are given. Throws if a line is missing, or is one too many.
 */
export function drawnOf(
  map: WebMap, picture: Picture, { labelWidths = {}, signatures = {} }: Partial<Written> = {},
): Drawing {
  const straight = drawingOf(map, picture);
  const routes = new Map(picture.lines.map((l) => [l.id, l]));
  if (routes.size !== picture.lines.length || routes.size !== straight.lines.length) {
    throw new Error(`the map shows ${straight.lines.length} lines, the picture ${picture.lines.length}`);
  }
  const lines = straight.lines.map((l): Line => {
    const drawn = routes.get(l.id);
    if (!drawn || [drawn.source, drawn.target].sort().join() !== [l.source, l.target].sort().join()) {
      throw new Error(`line ${l.id} isn't drawn between ${l.source} and ${l.target}`);
    }
    return { id: l.id, source: drawn.source, target: drawn.target, points: flattened(drawn.route) };
  });
  const labels = picture.lines.flatMap(({ id, label }): Label[] => {
    const width = labelWidths[id];
    if (width === undefined || label === null) return [];
    return [{ line: id, box: boxAround(label, width, HEIGHT) }];
  });
  const onLines = picture.lines.flatMap((line): Label[] => LINE_ENDS.flatMap((end) => {
    const spot = signatureSpot({ whole: line.route, signatures: line.signatures }, end);
    const width = signatures[line.id]?.[line[end]]?.width;
    if (spot === null || width === undefined) return [];
    return [{ line: line.id, box: boxAround(spot, width, SIGNATURE_HEIGHT) }];
  }));
  return { ...straight, lines, labels, signatures: onLines };
}

/**
 * What breaks R7 (no two cards overlap) or D8 (90 px between chains), a line
 * each. After an update, D8 is for `touched` only: the cards it placed or moved.
 */
export function broken(d: Drawing, touched?: ReadonlySet<string>): string[] {
  const out: string[] = [];
  const chain = chainOf(d);
  for (const [i, p] of d.cards.entries()) {
    for (const q of d.cards.slice(0, i)) {
      const dx = Math.max(p.x, q.x) - Math.min(p.x + p.width, q.x + q.width);
      const dy = Math.max(p.y, q.y) - Math.min(p.y + p.height, q.y + q.height);
      if (dx < 0 && dy < 0) out.push(`R7: ${p.id} and ${q.id} overlap`);
      else if (chain.get(p.id) !== chain.get(q.id) && (!touched || touched.has(p.id) || touched.has(q.id))) {
        const gap = Math.hypot(Math.max(0, dx), Math.max(0, dy));
        if (gap < 90) out.push(`D8: ${p.id} and ${q.id} are ${Math.round(gap)} px apart`);
      }
    }
  }
  return out;
}

/** One update, from the map and picture before it to those after it. */
export interface Update {
  was: WebMap;
  previous: Picture;
  map: WebMap;
  picture: Picture;
  /** The IDs of every connection there has been before the update: one of these is back by an undo. */
  earlier: ReadonlySet<string>;
  /** Whether the map looks as it did before a hub was unfolded. Then the old picture is back, faults and all (D15). */
  isBack?: boolean;
}

/** The cards in both pictures, and those of them that moved: by more than 1 px. */
export function movedBy({ previous, picture }: Pick<Update, "previous" | "picture">): { both: number; moved: string[] } {
  const both = Object.keys(picture.cards).filter((id) => id in previous.cards);
  const moved = both.filter((id) => {
    const [p, q] = [previous.cards[id], picture.cards[id]];
    return Math.abs(p.x - q.x) > 1 || Math.abs(p.y - q.y) > 1;
  });
  return { both: both.length, moved };
}

/**
 * The cards of the chains without a home that moved to their new connection
 * (D11). R3 and R4 don't count them, and "before" they are where they went.
 * Only a chain that a new line connects to another one that stayed may do so.
 */
export function carriedBy({ was, previous, map, picture, earlier }: Update): Set<string> {
  const after = drawingOf(map, picture);
  const connected = new Set(was.connections.map(pairOf));
  const connections = new Map(map.connections.map((c) => [c.id, c]));
  const isOld = ({ id }: Line) => {
    const c = connections.get(id);
    return !c || earlier.has(id) || connected.has(pairOf(c));
  };
  const chain = chainOf(after);
  const part = chainOf({ ...after, lines: after.lines.filter(isOld) });
  const there = after.cards.map((c) => c.id).filter((id) => id in previous.cards);
  const atHome = new Set(map.homes.map((id) => part.get(String(id))));
  return new Set(there.filter((id) => id in picture.placed && !atHome.has(part.get(id)) &&
    there.some((o) => chain.get(o) === chain.get(id) && part.get(o) !== part.get(id) && !(o in picture.placed))));
}

/**
 * The single systems of `isNew` that weren't put below every chain, a
 * line each (D12). `d` has the cards where they were put.
 */
function besideChains(d: Drawing, homes: readonly number[], isNew: readonly string[]): string[] {
  const chain = chainOf(d);
  const sizes = new Map<string, number>();
  for (const c of chain.values()) sizes.set(c, (sizes.get(c) ?? 0) + 1);
  // A home without a connection has its place among the chains.
  const isSingle = ({ id }: Card) => sizes.get(chain.get(id)!) === 1 && !homes.map(String).includes(id);
  const low = Math.max(...d.cards.filter((c) => !isSingle(c)).map((c) => c.y + c.height));
  return d.cards.filter((c) => isSingle(c) && isNew.includes(c.id) && c.y < low)
    .map((c) => `D12: single system ${c.id} is ${low - c.y} px too high to be below the chains`);
}

/** What an update breaks of R1 to R4, R7, D8, D12, D14 and D15, a line each. */
export function brokenBy(u: Update): string[] {
  const { was, previous, map, picture, earlier } = u;
  const { both, moved: all } = movedBy(u);
  const carried = carriedBy(u);
  const moved = all.filter((id) => !carried.has(id));
  const isNew = Object.keys(picture.cards).filter((id) => !(id in previous.cards));
  const after = drawingOf(map, picture);
  const out = broken(after, new Set([...isNew, ...all]));

  const homes = moved.filter((id) => map.homes.map(String).includes(id));
  if (homes.length > 0) out.push(`R1: home ${homes} moved`);
  const hub = map.dead_ends.find((d) => map.unfolded.includes(d.hub) && moved.includes(String(d.hub)))?.hub;
  if (hub !== undefined) out.push(`D14: hub ${hub} moved while unfolded`);
  const places = Object.keys(picture.cards).map((id) => [id, (carried.has(id) ? null : previous.cards[id]) ?? picture.placed[id]] as const);
  const before = drawingOf(map, { ...picture, cards: Object.fromEntries(places) });
  out.push(...besideChains(before, map.homes, isNew));
  if (moved.length === 0) return out;

  const faults = (d: Drawing) => {
    const { crossings, behind } = score(d);
    return crossings + behind;
  };
  const first = faults(before);
  const left = faults(after);
  // R2 to R4 aren't for folding, which brings back the picture from before.
  if (was.unfolded.some((hub) => !map.unfolded.includes(hub))) {
    if (!u.isBack && left > first) out.push(`D15: ${moved} went back, for ${first} faults before and ${left} after`);
    return out;
  }

  const connected = new Set(was.connections.map(pairOf));
  const line = map.connections.some((c) => !connected.has(pairOf(c)) && !earlier.has(c.id));
  const unfolds = map.unfolded.some((hub) => !was.unfolded.includes(hub));
  if (!line && !unfolds) out.push(`R2: ${moved} moved without a new line`);
  if (first === 0) out.push(`R3: ${moved} moved though there was no fault`);
  if (moved.length > 5 * (first - left)) out.push(`R4: ${moved.length} cards moved, for ${first} faults before and ${left} after`);
  if (moved.length > Math.max(8, 0.15 * both)) out.push(`R4: ${moved.length} of ${both} cards moved`);
  return out;
}

/**
 * What a tidy up breaks, a line each: R7, D8, and that it never leaves more
 * faults than there were, with lines as drawn (D47). One that found nothing
 * better may not have moved anything.
 */
export function brokenByTidyUp({ previous, map, picture }: Pick<Update, "previous" | "map" | "picture">): string[] {
  const { moved } = movedBy({ previous, picture });
  if (!picture.tidiedUp) return moved.length === 0 ? [] : [`D47: ${moved} moved, though nothing better was found`];
  const out = broken(drawingOf(map, picture));
  const [before, after] = [previous, picture].map((p) => {
    const { crossings, behind } = score(drawnOf(map, p));
    return crossings + behind;
  });
  if (after > before) out.push(`D47: ${after} faults, for ${before} before`);
  if (moved.length === 0) out.push("D47: it is the same picture");
  return out;
}

/** A card of each card's chain, the same for all cards of the chain. */
function chainOf(d: Drawing): Map<string, string> {
  const chain = new Map(d.cards.map((c) => [c.id, c.id]));
  for (const l of d.lines) {
    const [from, to] = [chain.get(l.source)!, chain.get(l.target)!];
    for (const [id, c] of chain) if (c === from) chain.set(id, to);
  }
  return chain;
}
