/**
 * Where the web puts the signatures of its lines (#806): each on its line, at
 * the card it leads into.
 */
import {
  LINE_ENDS, routeEnd, samePoint, signatureSpot,
  type Box, type LeadingSignature, type LineEnd, type PictureLine, type Point,
} from "../picture";
import type { Places } from "./stack";
import { boxOf, drawnOf, measured, rounded } from "./stroke";

/** A signature, and how wide it is on the page, in px. */
export interface SizedSignature extends LeadingSignature {
  width: number;
}

/** The known signatures of each connection, by its ID and then by the ID of the card that each leads into. */
export type SignaturesInto = Readonly<Record<string, Readonly<Record<string, SizedSignature>>>>;

/** A signature's height on the page. */
const HEIGHT = 12;
/** Between two signatures, in px. */
const APART = 2;
/** Spots along a line are this far apart. */
const STEP = 1;
/** What a px² of a card under a signature costs, where there is no room for it. One of another signature costs 1. */
const ON_CARD = 10;
/** Beside a line that is too short, a signature is looked for a spot this far along it and off it, in steps of so much. */
const BESIDE = { along: 60, off: 120, step: 2 };
/** What it costs to be on the side of the line where others between the same cards are: as much as being so much further away. */
const AMONG_OTHERS = 40;

/**
 * `lines`, between the cards at `places`, with those of `signatures` that lead
 * into a card at one of their ends. Each touches that card, or is as near to
 * it along its line as it can be without covering a card or another
 * signature. Past the line's middle it would seem to lead into the other card.
 * Where there is no room before that, it is beside the line, as near as can be.
 */
export function placeSignatures(lines: readonly PictureLine[], places: Places, signatures: SignaturesInto): PictureLine[] {
  const cards = Object.values(places).map(boxOf);
  const taken: Box[] = [];
  return lines.map((line) => {
    const placed = LINE_ENDS.flatMap((end) => {
      const signature = signatures[line.id]?.[line[end]];
      if (!signature) return [];
      const { width, ...written } = signature;
      const coveredAt = (p: Point) => {
        const box = signatureBox(p, width);
        return cards.reduce((sum, c) => sum + ON_CARD * shared(box, c, 0), 0) +
          taken.reduce((sum, t) => sum + shared(box, t, APART), 0);
      };
      const spots = spotsFrom(line, end);
      const [into, from] = [end, end === "source" ? "target" as const : "source" as const].map((e) => boxOf(places[line[e]]));
      const isNearer = (p: Point) => apart(signatureBox(p, width), into) <= apart(signatureBox(p, width), from);
      const p = spots.find((s) => coveredAt(s.p) === 0)?.p ??
        spotsBeside(spots, openSide(line, lines)).find((s) => coveredAt(s) === 0 && isNearer(s)) ??
        spots.map((s) => ({ p: s.p, covered: coveredAt(s.p) })).reduce((best, s) => (s.covered < best.covered ? s : best)).p;
      taken.push(signatureBox(p, width));
      const at = end === "source" ? line.route.from : routeEnd(line.route);
      return [[end, { ...written, offset: { x: tenths(p.x - at.x), y: tenths(p.y - at.y) }, shift: [0, 0] }]];
    });
    return placed.length === 0 ? line : { ...line, signatures: Object.fromEntries(placed) };
  });
}

/** The boxes of the signatures on `line`. With `before`, the line in the last picture, only of those that have changed since. */
export function boxesOn(line: PictureLine, signatures: SignaturesInto, before?: PictureLine): Box[] {
  return LINE_ENDS.flatMap((end) => {
    const [is, was] = [line.signatures?.[end], before?.signatures?.[end]];
    if (!is || (was && was.text === is.text && samePoint(was.offset, is.offset))) return [];
    return [signatureBox(signatureSpot({ whole: line.route, signatures: line.signatures }, end)!, signatures[line.id][line[end]].width)];
  });
}

/** How much `box` has in common with `other` with `room` added around it, in px². */
function shared(box: Box, other: Box, room: number): number {
  const width = Math.min(box[2], other[2] + room) - Math.max(box[0], other[0] - room);
  const height = Math.min(box[3], other[3] + room) - Math.max(box[1], other[1] - room);
  return width > 0 && height > 0 ? width * height : 0;
}

/** How far apart two boxes are, at most 0 if they touch or overlap. */
function apart(p: Box, q: Box): number {
  return Math.max(p[0] - q[2], q[0] - p[2], p[1] - q[3], q[1] - p[3]);
}

/** A point on a line, and the direction across it there. */
type Spot = ReturnType<ReturnType<typeof measured>["at"]>;

/** Spots along `line` from one `end` to its middle. */
function spotsFrom({ route }: PictureLine, end: LineEnd): Spot[] {
  const { length, at } = measured(drawnOf(route));
  const spots: Spot[] = [];
  for (let far = 0; far <= length / 2; far += STEP) {
    const { p, across } = at(end === "source" ? far : length - far);
    spots.push({ p: rounded(p), across });
  }
  return spots;
}

/**
 * The side of `line` where none of the other `lines` between its cards is: 1
 * in the direction across it, -1 in the other, and 0 if both are alike. They
 * are side by side in that direction (`drawLines`).
 */
function openSide(line: PictureLine, lines: readonly PictureLine[]): number {
  const all = lines.filter((l) => l.source === line.source && l.target === line.target);
  return Math.sign(all.indexOf(line) - (all.length - 1) / 2);
}

/** Where to look beside `spots`, nearest first, on the `open` side before the other. */
function spotsBeside(spots: readonly Spot[], open: number): Point[] {
  const beside: { p: Point; cost: number }[] = [];
  for (let along = 0; along < spots.length && along <= BESIDE.along; along += BESIDE.step) {
    const { p, across } = spots[along];
    for (let off = BESIDE.step; off <= BESIDE.off; off += BESIDE.step) {
      for (const side of [1, -1]) {
        beside.push({
          p: rounded({ x: p.x + side * off * across.x, y: p.y + side * off * across.y }),
          cost: along + off + (side === -open ? AMONG_OTHERS : 0),
        });
      }
    }
  }
  return beside.sort((p, q) => p.cost - q.cost).map(({ p }) => p);
}

/** The box of a signature `width` wide with its middle at `x`, `y`. */
function signatureBox({ x, y }: Point, width: number): Box {
  return [x - width / 2, y - HEIGHT / 2, x + width / 2, y + HEIGHT / 2];
}

const tenths = (n: number) => Math.round(n * 10) / 10;
