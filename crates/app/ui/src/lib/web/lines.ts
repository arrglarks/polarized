/**
 * How the web draws the lines between its cards (#688 D18, D19): curves that
 * leave a card in any direction, run through it in one sweep and pass no
 * other card. They follow from the cards' places alone, so the same picture
 * always has the same lines.
 */
import { middleOf, type Box, type LineRoute, type PictureLine, type Point } from "../picture";
import { roundedOff, wayAround } from "./around";
import { compare, type Chain, type Pair } from "./cards";
import type { Places } from "./stack";
import { boxOf, coincide, crossings, drawnOf, meet, passes, piece, routeOf, strokeOf, type Drawn, type Stroke } from "./stroke";
import { leaving } from "./turns";

/** Between the middles of two lines between the same two cards (D19), in px. */
const LANE = 43;
/** And between their ends: as much as this, but all within the card's height. */
const LANE_AT_CARD = 10;
const ENDS_WITHIN = 48;
/** Lines keep this far from other cards, if they can. */
const CLEAR = 7;
/** Closer than this to a card that two lines share, they don't cross yet but leave it. */
const LEAVING = 16;
/** What is wrong with a line. Passing behind a card is worst (D18). Two lines on top of each other look like one. */
const COST = { behind: 10, crossing: 3, onTop: 3, close: 0.6 };
/** How far along a line its curve follows the direction in which it leaves a card. */
const REACH = 0.38;

/** A curve to try: how much it bends to run through its cards in one sweep, and how far it bows to one side, in px. */
const TRIES = [1, 0.6, 0.25, 0]
  .flatMap((bend) => [0, 35, -35, 75, -75, 130, -130, 200, -200]
    .map((bow) => ({ bend, bow, cost: (1 - bend) * 0.8 + Math.abs(bow) / 120 })))
  .sort((p, q) => p.cost - q.cost);
/** How often every line is looked at again, once the others have changed. */
const ROUNDS = 3;
/** Ways around cards: how far from them, and from how far before a corner it is rounded off. */
const ROOMS = [18, 12, 7, 4];
const CUTS = [60, 36, 18, 6];
/** How far apart lines between the same two cards are where there is little room: as far as there is room for. */
const LANES_AROUND = [LANE, 20, 8];
/** How much longer such a way may be to cross one line fewer, in px. */
const DETOUR = 300;

/** The lines between two cards while their way is looked for. They get the same curve, side by side. */
interface Bundle {
  ids: readonly string[];
  a: End;
  b: End;
  drawn: Stroke[];
  /** Whether nothing is wrong with them, nor could be nicer. */
  fine: boolean;
}

interface End {
  card: string;
  corner: Point;
  middle: Point;
  /** The direction in which the lines leave the card. */
  out: Point;
  /** Whether no other card is connected to it: a line simply arrives there. */
  last: boolean;
}

/** The lines of `chains`, whose cards are at `places`, in the order they are drawn. */
export function drawLines(chains: readonly Chain[], places: Places): PictureLine[] {
  // Sorted by connection, so that the lines don't depend on which system is a home.
  const pairs = chains.flatMap((c) => c.lines).sort((p, q) => compare(p.ids[0], q.ids[0]));
  const cards = chains.flatMap((c) => c.cards).sort(compare).map((id) => ({ id, box: boxOf(places[id]) }));
  const bundles = bundlesOf(pairs, places);
  // All start out straight and then bend one by one, where that makes
  // nothing worse: so lines hardly ever cross more than straight ones do.
  for (const b of bundles) b.drawn = strokes(b, 0, 0);
  for (let round = 0; round < ROUNDS; round++) {
    for (const b of bundles) if (round === 0 || !b.fine) redraw(b, bundles, cards);
  }
  return bundles.flatMap((b) => b.ids.map((id, i): PictureLine => ({
    id, source: b.a.card, target: b.b.card, route: routeOf(b.drawn[i]), label: null, dashed: false,
  })));
}

/** Tells whether a line is the only one of `lines` between its two cards. */
export function aloneAmong(lines: readonly PictureLine[]): (line: PictureLine) => boolean {
  const pair = (l: PictureLine) => `${l.source} ${l.target}`;
  const joining = new Map<string, number>();
  for (const l of lines) joining.set(pair(l), (joining.get(pair(l)) ?? 0) + 1);
  return (line) => joining.get(pair(line)) === 1;
}

/** The faults a member sees between cards at `places`: how often `lines` as drawn cross, or pass behind a card. */
export function faultsOf(lines: readonly PictureLine[], places: Places): number {
  const cards = Object.entries(places).map(([id, p]) => ({ id, box: boxOf(p) }));
  const drawn = lines.map(({ source, target, route }) => ({ ends: [source, target], stroke: drawnOf(route) }));
  let sum = 0;
  drawn.forEach(({ ends, stroke }, i) => {
    for (const o of drawn.slice(0, i)) {
      const shared = ends.filter((id) => o.ends.includes(id)).map((id) => boxOf(places[id]));
      sum += crossings(stroke, o.stroke, shared, LEAVING);
    }
    // The outermost pixel of a card doesn't count, as in the rest of the rules' faults.
    sum += cards.filter((c) => !ends.includes(c.id) && passes(stroke, c.box, -1)).length;
  });
  return sum;
}

function bundlesOf(pairs: readonly Pair[], places: Places): Bundle[] {
  const near = new Map<string, string[]>();
  for (const { a, b } of pairs) {
    for (const [p, q] of [[a, b], [b, a]]) near.set(p, [...(near.get(p) ?? []), q]);
  }
  const out = new Map([...near].map(([id, others]) => {
    const directions = leaving(middleOf(places[id]), others.map((o) => middleOf(places[o])));
    return [id, new Map(others.map((o, i) => [o, directions[i]]))];
  }));
  const end = (card: string, other: string): End => ({
    card, corner: places[card], middle: middleOf(places[card]),
    out: out.get(card)!.get(other)!, last: near.get(card)!.length === 1,
  });
  return pairs.map(({ a, b, ids }) => ({ ids, a: end(a, b), b: end(b, a), drawn: [], fine: false }));
}

/** Gives `b` the best curve there is, or a way around the cards that every curve passes behind. */
function redraw(b: Bundle, bundles: readonly Bundle[], cards: readonly { id: string; box: Box }[]): void {
  const others = cards.filter((c) => c.id !== b.a.card && c.id !== b.b.card).map((c) => c.box);
  let least = Infinity;
  for (const { bend, bow, cost } of TRIES) {
    if (cost >= least) break;
    const drawn = strokes(b, bend, bow);
    const all = cost + wrongWith(b, drawn, others, bundles, least - cost);
    if (all < least) [b.drawn, least] = [drawn, all];
  }
  b.fine = least === 0;
  if (b.drawn.some((s) => isBehind(s, others))) b.drawn = pastCards(b, others, bundles) ?? b.drawn;
}

/** What is wrong with `drawn` as the lines of `b`. Stops adding up once that is `most`. */
function wrongWith(b: Bundle, drawn: readonly Stroke[], cards: readonly Box[], bundles: readonly Bundle[], most: number): number {
  let sum = 0;
  for (const s of drawn) {
    for (const c of cards) {
      if (!passes(s, c, CLEAR)) continue;
      sum += passes(s, c, 0) ? COST.behind : COST.close;
      if (sum >= most) return sum;
    }
  }
  for (const o of bundles) {
    if (o === b) continue;
    for (const s of drawn) sum += COST.crossing * crossed(b, s, o);
    if (sharesCard(b, o) && isOnTop(drawn, o)) sum += COST.onTop;
    if (sum >= most) return sum;
  }
  return sum;
}

function sharesCard({ a, b }: Bundle, o: Bundle): boolean {
  return a.card === o.a.card || a.card === o.b.card || b.card === o.a.card || b.card === o.b.card;
}

/** Whether one of the lines `drawn` runs on top of one of `o`. */
function isOnTop(drawn: readonly Stroke[], o: Bundle): boolean {
  return o.drawn.some((t) => drawn.some((s) => coincide(s, t)));
}

/** How often `s`, one of the lines of `b`, crosses those of `o`. */
function crossed(b: Bundle, s: Drawn, o: Bundle): number {
  if (!o.drawn.some((t) => meet(s.box, t.box, 0))) return 0;
  const shared = [b.a, b.b].filter((e) => e.card === o.a.card || e.card === o.b.card).map((e) => boxOf(e.corner));
  return o.drawn.reduce((sum, t) => sum + crossings(s, t, shared, LEAVING), 0);
}

function isBehind(s: Stroke, cards: readonly Box[]): boolean {
  return cards.some((c) => passes(s, c, 0));
}

/** The lines of `b` as curves between their cards, side by side in the order of their IDs, `apart` in the middle. */
function strokes({ ids, a, b }: Bundle, bend: number, bow: number, apart = LANE): Stroke[] {
  const [p, q] = [a.middle, b.middle];
  const [dx, dy] = [q.x - p.x, q.y - p.y];
  const size = Math.sqrt(dx * dx + dy * dy) || 1;
  const [ux, uy] = [dx / size, dy / size];
  const reach = size * REACH;
  let c1 = {
    x: p.x + reach * (ux + (a.out.x - ux) * bend) - uy * bow,
    y: p.y + reach * (uy + (a.out.y - uy) * bend) + ux * bow,
  };
  let c2 = {
    x: q.x + reach * (-ux + (b.out.x + ux) * bend) - uy * bow,
    y: q.y + reach * (-uy + (b.out.y + uy) * bend) + ux * bow,
  };
  // One sweep to a card at the end of a chain, not an S.
  if (b.last) c2 = { x: q.x + (c1.x - q.x) * 0.45, y: q.y + (c1.y - q.y) * 0.45 };
  else if (a.last) c1 = { x: p.x + (c2.x - p.x) * 0.45, y: p.y + (c2.y - p.y) * 0.45 };
  const atCard = ids.length === 1 ? 0 : Math.min(LANE_AT_CARD, apart, ENDS_WITHIN / (ids.length - 1));
  // The control points count for 3/4 of where a curve's middle is, its ends for the rest.
  const between = (apart - atCard / 4) / 0.75;
  return ids.map((_, i) => {
    const lane = i - (ids.length - 1) / 2;
    const aside = (at: Point, by: number): Point => ({ x: at.x - uy * by * lane, y: at.y + ux * by * lane });
    const whole: LineRoute = {
      from: aside(p, atCard),
      curves: [{ c1: aside(c1, between), c2: aside(c2, between), to: aside(q, atCard) }],
    };
    return strokeOf(whole, a.corner, b.corner);
  });
}

/**
 * The lines of `own` past `cards` that every curve passes behind: straight and
 * nearer to each other, if there is room for that and they cross no more, or
 * else led around corners. `null` if they don't get past the cards either way.
 */
function pastCards(own: Bundle, cards: readonly Box[], bundles: readonly Bundle[]): Stroke[] | null {
  const around = ledAround(own, cards, bundles);
  if (own.ids.length === 1) return around;
  const others = bundles.filter((o) => o !== own);
  const straight = LANES_AROUND.map((apart) => strokes(own, 0, 0, apart))
    .find((drawn) => !drawn.some((s) => isBehind(s, cards)) && !others.some((o) => isOnTop(drawn, o)));
  if (!straight || !around) return straight ?? around;
  const crossing = (drawn: readonly Stroke[]) => drawn.reduce((sum, s, i) =>
    sum + others.reduce((n, o) => n + crossed(own, s, o), 0) + crossed(own, s, { ...own, drawn: drawn.slice(0, i) }), 0);
  return isOnItself(around) || crossing(straight) <= crossing(around) ? straight : around;
}

/** Whether two of `drawn` run on top of each other. */
function isOnItself(drawn: readonly Stroke[]): boolean {
  return drawn.some((s, i) => drawn.slice(0, i).some((t) => coincide(s, t)));
}

/**
 * The lines of `own` led around the corners of `cards`, side by side in the
 * same order as curves are, and not on top of each other or of another line if
 * that can be helped. `null` if they don't get past the cards either.
 */
function ledAround(own: Bundle, cards: readonly Box[], bundles: readonly Bundle[]): Stroke[] | null {
  const { ids, a, b } = own;
  const others = bundles.filter((o) => o !== own);
  const toll = (p: Point, q: Point) =>
    DETOUR * others.reduce((sum, o) => sum + crossed(own, piece(p, q), o), 0);
  const [dx, dy] = [b.middle.x - a.middle.x, b.middle.y - a.middle.y];
  let onTop: Stroke[] | null = null;
  for (const lane of ids.length === 1 ? [0] : LANES_AROUND) {
    for (const room of ROOMS) {
      const way = (out: number) => wayAround(a.middle, b.middle, { cards, room, out: room + 4 + out, toll });
      const first = way(0);
      if (first === null) continue;
      // The way bends to one side of the straight line. On its left, the last line is the inner one.
      const aside = first.reduce((sum, p) => sum + dx * (p.y - a.middle.y) - dy * (p.x - a.middle.x), 0);
      const drawn = ids.map((_, i) => {
        const inside = aside < 0 ? ids.length - 1 - i : i;
        const along = inside === 0 ? first : way(lane * inside);
        return along && softened(along, own, cards);
      });
      if (!drawn.every((s) => s !== null)) continue;
      if (!isOnItself(drawn) && !others.some((o) => isOnTop(drawn, o))) return drawn;
      onTop ??= drawn;
    }
  }
  return onTop;
}

/** The line along `way` with its corners as round as `cards` allow, or `null` if it passes behind one anyhow. */
function softened(way: readonly Point[], { a, b }: Bundle, cards: readonly Box[]): Stroke | null {
  for (const cut of CUTS) {
    const s = strokeOf(roundedOff(way, cut), a.corner, b.corner);
    if (!isBehind(s, cards)) return s;
  }
  return null;
}
