/**
 * Where the web puts the signatures of its lines (#806): each on its line, at
 * the card it leads into.
 */
import {
  LINE_ENDS, routeEnd, samePoint, signatureSpot,
  type Box, type LeadingSignature, type LineEnd, type PictureLine, type Point,
} from "../picture";
import { aloneAmong } from "./lines";
import type { Places } from "./stack";
import { boxOf, drawnOf, measured } from "./stroke";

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

/**
 * `lines`, between the cards at `places`, with those of `signatures` that lead
 * into a card at one of their ends. Each touches that card, or is as near to
 * it along its line as it can be without covering a card or another
 * signature. Past the line's middle it would seem to lead into the other card.
 * Where there is no room before that, it goes beside the line, unless that is
 * one of several between its cards: beside it, it would look like the next
 * one's. If there is no room either, it covers as little as it can.
 */
export function placeSignatures(lines: readonly PictureLine[], places: Places, signatures: SignaturesInto): PictureLine[] {
  const cards = Object.values(places).map(boxOf);
  const taken: Box[] = [];
  const isAlone = aloneAmong(lines);
  return lines.map((line) => {
    const placed = LINE_ENDS.flatMap((end) => {
      const signature = signatures[line.id]?.[line[end]];
      if (!signature) return [];
      const { width, ...written } = signature;
      const p = spotFor(spotsFrom(line, end), width, isAlone(line), cards, taken);
      taken.push(signatureBox(p, width));
      const from = end === "source" ? line.route.from : routeEnd(line.route);
      return [[end, { ...written, offset: { x: tenths(p.x - from.x), y: tenths(p.y - from.y) }, shift: [0, 0] }]];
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

/**
 * The first of `spots` where a signature `width` wide covers nothing, or else,
 * if its line is `alone`, the first one beside them. If there is none, the
 * one where it covers least.
 */
function spotFor(spots: readonly Spot[], width: number, alone: boolean, cards: readonly Box[], taken: readonly Box[]): Point {
  let best: Point = spots[0].p;
  let least = Infinity;
  const isClear = (p: Point) => {
    const box = signatureBox(p, width);
    const covered = cards.reduce((sum, c) => sum + ON_CARD * shared(box, c, 0), 0) +
      taken.reduce((sum, t) => sum + shared(box, t, APART), 0);
    if (covered < least) [best, least] = [p, covered];
    return covered === 0;
  };
  if (spots.some(({ p }) => isClear(p)) || !alone) return best;
  // Far enough to be beside a signature that is on the line.
  spots.some(({ p, across }) => {
    const off = Math.abs(across.x) * width + Math.abs(across.y) * HEIGHT + 2 * APART;
    return [off, -off].some((by) => isClear({ x: p.x + across.x * by, y: p.y + across.y * by }));
  });
  return best;
}

/** How much `box` has in common with `other` with `room` added around it, in px². */
function shared(box: Box, other: Box, room: number): number {
  const width = Math.min(box[2], other[2] + room) - Math.max(box[0], other[0] - room);
  const height = Math.min(box[3], other[3] + room) - Math.max(box[1], other[1] - room);
  return width > 0 && height > 0 ? width * height : 0;
}

/** A point on a line, and the direction across it there. */
type Spot = ReturnType<ReturnType<typeof measured>["at"]>;

/** Spots along `line` from one `end` to its middle. */
function spotsFrom({ route }: PictureLine, end: LineEnd): Spot[] {
  const { length, at } = measured(drawnOf(route));
  const spots: Spot[] = [];
  for (let far = 0; far <= length / 2; far += STEP) spots.push(at(end === "source" ? far : length - far));
  return spots;
}

/** The box of a signature `width` wide with its middle at `x`, `y`. */
function signatureBox({ x, y }: Point, width: number): Box {
  return [x - width / 2, y - HEIGHT / 2, x + width / 2, y + HEIGHT / 2];
}

const tenths = (n: number) => Math.round(n * 10) / 10;
