/**
 * The tree as a picture (GLOSSARY "Tree"): `layout.ts` says where its cards
 * go, and this adds what else is the tree's own. That is the sides of the
 * cards its lines run between, their routes, the ends their labels sit at, the
 * signatures that lead into its systems (#805), and the dashes of the
 * connections that aren't part of it.
 */
import { bezier, type Ends } from "./bezier";
import {
  centred,
  clearSpot,
  coversAny,
  labelBox,
  LABEL_BOX,
  LABEL_GAP,
  labelSpot,
  packedSpot,
  signatureSize,
  type FindSpot,
  type LabelEnd,
} from "./labelSpot";
import type { FindSignature } from "./leadingSignature";
import { layout, type LaidEdge, type TreeDirection } from "./layout";
import {
  CARD,
  groupCardId,
  systemCardId,
  unknownCardId,
  unknownKey,
  type Box,
  type LabelSpot,
  type LeadingSignature,
  type Picture,
  type PictureLine,
  type PlacedSignature,
  type Point,
  type ShownMap,
} from "./picture";

/** A line before it has a route and a label spot. */
type Bare = Pick<PictureLine, "id" | "source" | "target" | "dashed"> & {
  labelled: boolean;
  /** How far beside the middle of its cards' sides it is drawn, in px: down
   * the map, or to the right when the tree grows top to bottom. */
  aside: number;
  /** How far out from its cards its middle is if it is drawn as an arc beside
   * them (`isArc`), in px. `null` if no other connection joins the two. */
  out: number | null;
};

type Cards = Picture["cards"];

/** The signature on each line that has one. */
type Signatures = ReadonlyMap<Bare, PlacedSignature>;

/** `map` drawn as a tree growing in `direction`, with the signatures that
 * `signatureOf` knows. A folded group is laid out like a dead end of its hub. */
export function treePicture(map: ShownMap, direction: TreeDirection, signatureOf: FindSignature = () => null): Picture {
  const hubs = new Set(map.systems.map((s) => s.id));
  const groups = map.groups.filter((g) => hubs.has(g.hub));
  // To the layout a group is one more system, under an ID no system has:
  // minus its hub's.
  const laid = layout(
    {
      homes: map.homes,
      systems: [...map.systems, ...groups.map((g) => ({ id: -g.hub, folded: g.systems ?? [] }))],
      connections: [
        ...map.connections,
        ...groups.map((g) => ({ id: groupCardId(g.hub), a: g.hub, b: -g.hub, collapsed: false })),
      ],
      unknowns: map.unknowns,
    },
    direction,
  );
  const unknowns = map.unknowns.filter((u) => laid.unknowns[unknownKey(u)]);
  const cards = Object.fromEntries([
    ...map.systems.map((s) => [systemCardId(s.id), laid.positions[s.id]] as const),
    ...groups.map((g) => [groupCardId(g.hub), laid.positions[-g.hub]] as const),
    ...unknowns.map((u) => [unknownCardId(u), laid.unknowns[unknownKey(u)]] as const),
  ]);
  const connections = new Set(map.connections.map((c) => c.id));
  const joining = laid.edges.filter((e) => connections.has(e.id));
  const lanes = lanesOf(joining);
  const lines: Bare[] = [
    ...joining.map((e, i) => ({
      id: e.id,
      source: systemCardId(e.source),
      target: systemCardId(e.target),
      dashed: e.crossLink,
      labelled: true,
      ...lanes[i],
    })),
    ...groups.map(({ hub }) => ({
      id: groupCardId(hub),
      source: systemCardId(hub),
      target: groupCardId(hub),
      dashed: false,
      labelled: false,
      aside: 0,
      out: null,
    })),
    ...unknowns.map((u) => ({
      id: unknownCardId(u),
      source: systemCardId(u.system),
      target: unknownCardId(u),
      dashed: false,
      labelled: true,
      aside: 0,
      out: null,
    })),
  ];
  const signatures = signaturesInto(cards, lines, direction, signatureOf);
  const labels = (direction === "top-to-bottom" ? labelsAbove : labelsAtEnds)(cards, lines, signatures);
  return {
    cards,
    lines: lines.map((line, i) => ({
      id: line.id,
      source: line.source,
      target: line.target,
      dashed: line.dashed,
      route: bezier(endsOf(line, cards, direction, OFF_CARD)),
      label: labels[i],
      signature: signatures.get(line) ?? null,
    })),
  };
}

/** Between connections that join the same two systems, in px (#688 D25). */
const APART = 20;

/** The lane each of `edges` is drawn in: those between the same two systems
 * side by side in the order given, around where a single one goes. */
function lanesOf(edges: readonly LaidEdge[]): Pick<Bare, "aside" | "out">[] {
  const pair = (e: LaidEdge) => `${e.source} ${e.target}`;
  const joining = tally(edges.map(pair));
  const before = new Map<string, number>();
  return edges.map((e) => {
    const all = joining.get(pair(e))!;
    const nth = before.get(pair(e)) ?? 0;
    before.set(pair(e), nth + 1);
    return { aside: (nth - (all - 1) / 2) * APART, out: all > 1 ? (all - nth) * APART : null };
  });
}

/** Whether `line` is one of several between two cards of one column, or of
 * one row top to bottom. Those are arcs beside the two cards: from side to side
 * there is no room for three (#714). */
function isArc({ out, source, target }: Bare, cards: Cards, direction: TreeDirection): boolean {
  const level = direction === "top-to-bottom" ? "y" : "x";
  return out !== null && cards[source][level] === cards[target][level];
}

/** How far off its cards' edges a line starts and ends, in px. */
const OFF_CARD = 1;

/** Where `line` leaves its source and arrives at its target: in the middle
 * of their sides or `aside` that, `off` px outside them. */
function endsOf(line: Bare, cards: Cards, direction: TreeDirection, off: number): Ends {
  const { aside } = line;
  const [from, to] = [cards[line.source], cards[line.target]];
  // Arcs go one inside the other. The source is the upper or left card
  // (`layout.ts`), so the first to leave it is the outermost and arrives last.
  const out = isArc(line, cards, direction) ? line.out! - off : undefined;
  if (direction === "top-to-bottom") {
    const under = ({ x, y }: Point, by: number) => ({ x: x + CARD.width / 2 + by, y: y + CARD.height + off });
    const source = { source: under(from, aside), sourceSide: "bottom" } as const;
    if (out !== undefined) return { ...source, target: under(to, -aside), targetSide: "bottom", out };
    return { ...source, target: { x: to.x + CARD.width / 2 + aside, y: to.y - off }, targetSide: "top", aside };
  }
  const beside = ({ x, y }: Point, by: number) => ({ x: x + CARD.width + off, y: y + CARD.height / 2 + by });
  const source = { source: beside(from, aside), sourceSide: "right" } as const;
  if (out !== undefined) return { ...source, target: beside(to, -aside), targetSide: "right", out };
  return { ...source, target: { x: to.x - off, y: to.y + CARD.height / 2 + aside }, targetSide: "left", aside };
}

/** Between two signatures side by side above a card, in px. */
const SIGNATURES_APART = 2;

/**
 * The signature that leads into a system, on each of the tree's own `lines`
 * that `signatureOf` knows one for (#805): where the line meets the card, at its
 * left or, top to bottom, above it. There the lines of several connections
 * between the same two systems are nearer each other than a signature is wide,
 * so theirs are spread out around them. Lines outside the tree have none: they
 * all meet at the card's middle, and nobody could tell which is whose.
 */
function signaturesInto(cards: Cards, lines: readonly Bare[], direction: TreeDirection, signatureOf: FindSignature): Signatures {
  const down = direction === "top-to-bottom";
  const into = new Map<string, { line: Bare; signature: LeadingSignature; at: number }[]>();
  for (const line of lines) {
    const signature = line.labelled && !line.dashed ? signatureOf(line.id, Number(line.source)) : null;
    if (signature === null) continue;
    const at = endsOf(line, cards, direction, OFF_CARD).target.x;
    into.set(line.target, [...(into.get(line.target) ?? []), { line, signature, at }]);
  }
  const placed = new Map<Bare, PlacedSignature>();
  for (const here of into.values()) {
    const ats = here.map(({ at }) => at);
    const spread = down ? spreadOut(ats, here.map(({ signature }) => signatureSize(signature.text).width)) : ats;
    for (const [i, { line, signature, at }] of here.entries()) {
      placed.set(line, { ...signature, offset: { x: spread[i] - at, y: 0 }, shift: down ? [0, -50] : [-50, 0] });
    }
  }
  return placed;
}

/** Where things as wide as `widths`, centred on `ats` from left to right, go so
 * that none covers the next. Their middle stays where it is. */
function spreadOut(ats: readonly number[], widths: readonly number[]): number[] {
  const to: number[] = [];
  for (const [i, at] of ats.entries()) {
    const clear = i === 0 ? at : to[i - 1] + (widths[i - 1] + widths[i]) / 2 + SIGNATURES_APART;
    to.push(Math.max(at, clear));
  }
  const off = to.reduce((sum, x, i) => sum + x - ats[i], 0) / to.length;
  return to.map((x) => x - off);
}

/** The box of `line`'s signature, top to bottom. */
function signatureBox(line: Bare, { text, offset }: PlacedSignature, cards: Cards): Box {
  const { width, height } = signatureSize(text);
  const { x, y } = endsOf(line, cards, "top-to-bottom", OFF_CARD).target;
  const left = x + offset.x - width / 2;
  return [left, y - height, left + width, y];
}

/**
 * The label spot of each of `lines`, top to bottom. Two in their lines'
 * middles would overlap in a hub's fan: each goes above its line's lower card
 * instead, past the signatures and the hub's badge there, where siblings are
 * far enough apart for it. Only one line of the tree comes in there; any other
 * line (a cross-link, or a second connection between the same two systems) gets
 * a spot clear of the cards, of the signatures and of the labels already placed.
 * Arcs beside a row come last, so no other label gives way to theirs (#714).
 * Where the spots run out, some of them are placed anew (`uncovered`).
 */
function labelsAbove(cards: Cards, lines: Bare[], signatures: Signatures): (LabelSpot | null)[] {
  // Each card, with the label above it. Several signatures can stick out there.
  const taken = [
    ...Object.values(cards).map(({ x, y }): Box => [
      x,
      y - LABEL_GAP - LABEL_BOX.height,
      x + CARD.width,
      y + CARD.height,
    ]),
    ...[...signatures].map(([line, signature]) => signatureBox(line, signature, cards)),
  ];
  const spots = new Map<Bare, LabelSpot>();
  const above = new Set<string>();
  const others = lines.filter((line) => {
    if (!line.labelled) return false;
    if (line.dashed || above.has(line.target)) return true;
    above.add(line.target);
    const to = cards[line.target];
    spots.set(line, centred({ x: to.x + CARD.width / 2, y: to.y - LABEL_GAP - LABEL_BOX.height / 2 }));
    return false;
  });
  const arc = (line: Bare) => isArc(line, cards, "top-to-bottom");
  const inTurn = [...others.filter((line) => !arc(line)), ...others.filter(arc)];
  for (const [line, spot] of uncovered(cards, inTurn, taken)) spots.set(line, spot);
  return lines.map((line) => spots.get(line) ?? null);
}

/** Labels put in their places one after another. */
interface Placed {
  spots: Map<Bare, LabelSpot>;
  /** The lines there was no clear spot for: their labels are in the middle. */
  failed: Bare[];
}

/** Places the labels of `lines`, in that order, clear of `taken` and of each other. */
function place(cards: Cards, lines: readonly Bare[], taken: readonly Box[], find: FindSpot): Placed {
  const boxes = [...taken];
  const failed: Bare[] = [];
  const spots = new Map<Bare, LabelSpot>();
  for (const line of lines) {
    // Measured from the cards' edges, not from where the line is drawn.
    const ends = endsOf(line, cards, "top-to-bottom", 0);
    const clear = find(ends, boxes);
    if (clear === null) failed.push(line);
    const spot = clear ?? labelSpot(ends, null);
    spots.set(line, spot);
    boxes.push(labelBox(spot));
  }
  return { spots, failed };
}

/** How often `uncovered` places labels anew at most. That is enough for a hub
 * with two connections to each of 14 systems. With many more there is no room
 * for all labels, and some still cover each other. */
const TRIES = 20;

/**
 * A spot for the label of each of `lines`, placed in that order. Below a hub
 * with several connections to several systems the spots can run out (#724).
 * Then the labels of that hub's parallel lines are packed closer, and with them
 * any other that is covered. Those that found no spot go first, until all fit
 * or `TRIES` are up. All other labels stay where they are.
 */
function uncovered(cards: Cards, lines: readonly Bare[], taken: readonly Box[]): Map<Bare, LabelSpot> {
  const { spots, failed } = place(cards, lines, taken, clearSpot);
  if (failed.length === 0) return spots;
  const hubs = new Set(failed.map((line) => line.source));
  const parallel = (line: Bare) => line.out !== null && !isArc(line, cards, "top-to-bottom");
  const boxOf = (line: Bare) => labelBox(spots.get(line)!);
  const inTheWay = failed.map(boxOf);
  const moves = (line: Bare) => (parallel(line) && hubs.has(line.source)) || coversAny(boxOf(line), inTheWay);
  const others = lines.filter((line) => !moves(line));
  const kept = [...taken, ...others.map(boxOf)];

  let order = lines.filter(moves);
  let best: Placed = { spots, failed };
  let last = best;
  for (let i = 0; i < TRIES && best.failed.length > 0; i++) {
    const first = last.failed;
    order = [...first, ...order.filter((line) => !first.includes(line))];
    last = place(cards, order, kept, packedSpot);
    if (last.failed.length < best.failed.length) best = last;
  }
  return new Map([...spots, ...best.spots]);
}

/**
 * The label spot of each of `lines`, left to right, counting every line
 * drawn at a card: connections, lines to unknown systems and to a folded
 * group card. A card's lines in meet at its left and its lines out at its
 * right, so two labels sent to the same side of a card would sit on top of
 * each other: those stay in their lines' middles. The middles of arcs beside
 * a column are level with each other, with no room for a second label. So
 * those have theirs next to the card they leave, one under the other (#688 D25).
 * A label makes room for the signatures at its line's target, its own or not (#805).
 */
function labelsAtEnds(cards: Cards, lines: Bare[], signatures: Signatures): (LabelSpot | null)[] {
  const widest = new Map<string, number>();
  for (const [{ target }, { text }] of signatures) {
    widest.set(target, Math.max(widest.get(target) ?? 0, signatureSize(text).width));
  }
  const linesAt = tally(lines.flatMap((l) => [l.source, l.target]));
  const fewer = (line: Bare): LabelEnd => {
    const source = linesAt.get(line.source)!;
    const target = linesAt.get(line.target)!;
    return source < target ? "source" : target < source ? "target" : null;
  };
  const inColumn = (line: Bare) => isArc(line, cards, "left-to-right");
  const endOf = (line: Bare): LabelEnd => (inColumn(line) ? "source" : fewer(line));
  const side = (line: Bare, end: "source" | "target") => `${line[end]} ${end}`;
  const labelsAt = tally(
    lines.flatMap((line) => {
      const end = line.labelled ? endOf(line) : null;
      return end === null ? [] : [side(line, end)];
    }),
  );
  return lines.map((line) => {
    if (!line.labelled) return null;
    const ends = endsOf(line, cards, "left-to-right", OFF_CARD);
    // Level with where it leaves: its bend may be too tight for a label on it.
    if (inColumn(line)) return { x: ends.source.x + LABEL_GAP, y: ends.source.y, shift: [50, 0] };
    const end = fewer(line);
    const alone = end !== null && labelsAt.get(side(line, end)) === 1;
    return labelSpot(ends, alone ? end : null, widest.get(line.target));
  });
}

/** How many times each of `keys` comes up. */
function tally(keys: string[]): Map<string, number> {
  const counts = new Map<string, number>();
  for (const k of keys) counts.set(k, (counts.get(k) ?? 0) + 1);
  return counts;
}
