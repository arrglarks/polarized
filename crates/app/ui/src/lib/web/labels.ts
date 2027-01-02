/**
 * Where the web puts the lines' labels (#688 D22): on the middle of the line,
 * or as near to it along the line as there is room, or else beside it.
 */
import { groupCardId, samePlaces, sameRoute, type Box, type PictureLine, type Point } from "../picture";
import { boxesOn, type SignaturesInto } from "./signatures";
import type { Places } from "./stack";
import { boxOf, drawnOf, measured, meet, passes, type Drawn } from "./stroke";

/** The width of each line's label in px, by the line's ID. A line that shows none is left out. */
export type LabelWidths = Readonly<Record<string, number>>;

/** A label's height, with a little air. */
const HEIGHT = 16;
/** Room for what a line without a text may say later, such as "XL · 3h". */
const NO_TEXT = 40;
/** Spots along a line are this far apart, starting from its middle. */
const STEP = 10;
/** Between a line and a label beside it: no more than takes it past a card. */
const BESIDE = [5, 17, 29, 41];
/** Labels keep this far from lines that aren't theirs, and from cards if they can. */
const FROM_LINES = 2;
const FROM_CARDS = 4;
/** And this far from signatures. */
const FROM_SIGNATURES = 1;
/** What a card, a signature, another label or another line on a label costs (D22). */
const COST = { covered: 12, struck: 1.5 };
/** And what makes a spot less nice: each px from the middle, not being on the line, each px from it, and a card right beside it. */
const LESS_NICE = { perPx: 1 / 240, beside: 2.5, perPxOff: 1 / 12, tight: 0.6 };
/** How often every label is looked at again, once the others have moved. */
const ROUNDS = 4;

interface Spot extends Point {
  box: Box;
  /** What its place on the line costs. */
  cost: number;
  /** What the cards, signatures and other lines there cost, worked out when it is first needed. */
  there: { wrong: number; tight: number } | null;
}

interface Label {
  /** Which line it belongs to. */
  line: number;
  /** Where it could go, nicest first. */
  spots: Spot[];
  /** Where it was, if its line still goes the same way. */
  was: Spot | null;
  at: Spot | null;
}

/** The picture before, as far as labels go on from it. One that was saved has no lines. */
interface Before {
  cards: Places;
  lines?: readonly PictureLine[];
}

/**
 * `lines`, between the cards at `places` and with their `signatures` placed,
 * with a spot for each label. If no card and no line has changed since
 * `previous`, every label stays, however long its text is by now (D23), but
 * for those that a signature has come to cover (#806). Otherwise one whose
 * line hasn't changed leaves its spot only for one with less on it.
 */
export function placeLabels(
  lines: readonly PictureLine[], places: Places, widths: LabelWidths, signatures: SignaturesInto, previous: Before | null,
): PictureLine[] {
  const before = new Map(previous?.lines?.map((l) => [l.id, l]));
  const spotBefore = (l: PictureLine) => {
    const was = before.get(l.id);
    return was && sameRoute(was.route, l.route) ? was.label : null;
  };
  const sameWays = previous !== null && before.size === lines.length && samePlaces(previous.cards, places) &&
    lines.every((l) => !hasLabel(l) || spotBefore(l) !== null);
  const changed = sameWays ? lines.flatMap((l) => boxesOn(l, signatures, before.get(l.id))) : [];
  if (sameWays && changed.length === 0) return lines.map((l) => ({ ...l, label: spotBefore(l) }));
  const stays = ({ was }: Label) => sameWays && !changed.some((box) => meet(was!.box, box, 0));

  const drawn = lines.map((l) => drawnOf(l.route));
  const isAlone = (l: PictureLine) => lines.every((o) => o === l || o.source !== l.source || o.target !== l.target);
  const labels = lines.flatMap((l, line): Label[] => {
    if (!hasLabel(l)) return [];
    const width = widths[l.id] ?? NO_TEXT;
    const at = spotBefore(l);
    const was = at && spotAt(at, width, 0);
    return [{ line, spots: spotsOn(drawn[line], width, isAlone(l)), was, at: was }];
  });
  const shows = ({ line }: Label) => Object.hasOwn(widths, lines[line].id);
  const around = {
    cards: Object.values(places).map(boxOf),
    signatures: lines.flatMap((l) => boxesOn(l, signatures)),
    drawn,
  };
  const [staying, moving] = [labels.filter(stays), labels.filter((l) => !stays(l))];
  // Labels without a text take no room from the others.
  settle(moving.filter(shows), staying.filter(shows), around);
  settle(moving.filter((l) => !shows(l)), [...labels.filter(shows), ...staying.filter((l) => !shows(l))], around);

  const spots = new Map(labels.map((l) => [l.line, l.at!]));
  return lines.map((l, i) => {
    const at = spots.get(i);
    return at === undefined ? l : { ...l, label: { x: at.x, y: at.y, shift: [0, 0] } };
  });
}

/** What is there before any label is: the boxes of cards and signatures, and the lines. */
interface Around {
  cards: readonly Box[];
  signatures: readonly Box[];
  drawn: readonly Drawn[];
}

/** Gives each of `labels` its spot, among those of `taken`, which stay. */
function settle(labels: readonly Label[], taken: readonly Label[], { cards, signatures, drawn }: Around): void {
  const thereAt = (s: Spot, line: number) => (s.there ??= {
    wrong: COST.covered * cards.filter((c) => meet(s.box, c, 0)).length +
      COST.covered * signatures.filter((b) => meet(s.box, b, FROM_SIGNATURES)).length +
      COST.struck * drawn.filter((d, i) => i !== line && passes(d, s.box, FROM_LINES)).length,
    tight: cards.some((c) => meet(s.box, c, FROM_CARDS)) ? LESS_NICE.tight : 0,
  });
  for (let round = 0; round < ROUNDS; round++) {
    let moved = false;
    for (const label of labels) {
      const others = [...taken, ...labels].flatMap((o) => (o !== label && o.at !== null ? [o.at.box] : []));
      const wrongAt = (s: Spot) =>
        thereAt(s, label.line).wrong + COST.covered * others.filter((o) => meet(s.box, o, 0)).length;
      let best = label.spots[0];
      let least = Infinity;
      for (const s of label.spots) {
        if (s.cost >= least) break;
        const cost = s.cost + wrongAt(s) + thereAt(s, label.line).tight;
        if (cost < least) [best, least] = [s, cost];
      }
      if (label.was !== null && wrongAt(label.was) <= wrongAt(best)) best = label.was;
      if (best !== label.at) [label.at, moved] = [best, true];
    }
    if (!moved) break;
  }
}

/** Whether a line can have a label: all but the one to folded dead ends. */
function hasLabel({ source, target }: PictureLine): boolean {
  return target !== groupCardId(Number(source));
}

/** The spot for a label `width` wide with its middle at `x`, `y`. */
function spotAt({ x, y }: Point, width: number, cost: number): Spot {
  return { x, y, box: [x - width / 2, y - HEIGHT / 2, x + width / 2, y + HEIGHT / 2], cost, there: null };
}

/**
 * Where a label `width` wide could go on the line `drawn`, nicest first, and
 * beside it if it is `alone` between its cards: a label beside one of several
 * lines would look like the next one's.
 */
function spotsOn(drawn: Drawn, width: number, alone: boolean): Spot[] {
  const spots: Spot[] = [];
  const add = (x: number, y: number, cost: number) => {
    spots.push(spotAt({ x: Math.round(x * 10) / 10, y: Math.round(y * 10) / 10 }, width, cost));
  };
  for (const { p, across, far } of stepsAlong(drawn)) {
    const cost = far * LESS_NICE.perPx;
    add(p.x, p.y, cost);
    if (!alone) continue;
    const half = (Math.abs(across.x) * width + Math.abs(across.y) * HEIGHT) / 2;
    for (const room of BESIDE) {
      const beside = cost + LESS_NICE.beside + (room - BESIDE[0]) * LESS_NICE.perPxOff;
      for (const off of [room + half, -room - half]) add(p.x + across.x * off, p.y + across.y * off, beside);
    }
  }
  return spots.sort((p, q) => p.cost - q.cost);
}

/** Points along a line from its middle outwards, with the direction across it and how far along it they are from there. */
function stepsAlong(drawn: Drawn): { p: Point; across: Point; far: number }[] {
  const { length, at } = measured(drawn);
  const steps: { p: Point; across: Point; far: number }[] = [];
  for (let k = 0; k * STEP < length / 2; k++) {
    for (const way of k === 0 ? [0] : [1, -1]) steps.push({ ...at(length / 2 + way * k * STEP), far: k * STEP });
  }
  return steps;
}
