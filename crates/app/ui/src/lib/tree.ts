/**
 * The tree as a picture (GLOSSARY "Tree"): `layout.ts` says where its cards
 * go, and this adds what else is the tree's own. That is the sides of the
 * cards its lines run between, their routes, the ends their labels sit at,
 * and the dashes of the connections that aren't part of it.
 */
import { bezier, type Ends } from "./bezier";
import {
  centred,
  clearSpot,
  labelBox,
  LABEL_BOX,
  LABEL_GAP,
  labelSpot,
  type LabelEnd,
} from "./labelSpot";
import { layout, type LaidEdge, type TreeDirection } from "./layout";
import {
  CARD,
  groupCardId,
  systemCardId,
  unknownCardId,
  unknownKey,
  type Box,
  type LabelSpot,
  type Picture,
  type PictureLine,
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

/** `map` drawn as a tree growing in `direction`. A folded group is laid out
 * like a dead end of its hub. */
export function treePicture(map: ShownMap, direction: TreeDirection): Picture {
  const hubs = new Set(map.systems.map((s) => s.id));
  const groups = map.groups.filter((g) => hubs.has(g.hub));
  // To the layout a group is one more system, under an ID no system has:
  // minus its hub's.
  const laid = layout(
    {
      homes: map.homes,
      systems: [...map.systems, ...groups.map((g) => ({ id: -g.hub }))],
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
  const labels = direction === "top-to-bottom" ? labelsAbove(cards, lines) : labelsAtEnds(cards, lines);
  return {
    cards,
    lines: lines.map((line, i) => ({
      id: line.id,
      source: line.source,
      target: line.target,
      dashed: line.dashed,
      route: bezier(endsOf(line, cards, direction, OFF_CARD)),
      label: labels[i],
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

/**
 * The label spot of each of `lines`, top to bottom. A label can be a little
 * wider than a card, so two in their lines' middles would overlap in a
 * hub's fan: each goes above its line's lower card instead, past the hub's
 * badge there, where siblings are far enough apart for it. Only one line of
 * the tree comes in there; any other line (a cross-link, or a second
 * connection between the same two systems) gets a spot clear of the cards
 * and of the labels already placed. Arcs beside a row come last, so no other
 * label gives way to theirs (#714).
 */
function labelsAbove(cards: Cards, lines: Bare[]): (LabelSpot | null)[] {
  // Each card, with the label above it, which sticks out on both sides.
  const out = (LABEL_BOX.width - CARD.width) / 2;
  const taken = Object.values(cards).map(({ x, y }): Box => [
    x - out,
    y - LABEL_GAP - LABEL_BOX.height,
    x + CARD.width + out,
    y + CARD.height,
  ]);
  const above = new Set<string>();
  const spotOf = (line: Bare): LabelSpot => {
    if (!line.dashed && !above.has(line.target)) {
      above.add(line.target);
      const to = cards[line.target];
      return centred({
        x: to.x + CARD.width / 2,
        y: to.y - LABEL_GAP - LABEL_BOX.height / 2,
      });
    }
    // Measured from the cards' edges, not from where the line is drawn.
    const spot = clearSpot(endsOf(line, cards, "top-to-bottom", 0), taken);
    taken.push(labelBox(spot));
    return centred(spot);
  };
  const labelled = lines.filter((line) => line.labelled);
  const last = (line: Bare) => isArc(line, cards, "top-to-bottom");
  const inTurn = [...labelled.filter((line) => !last(line)), ...labelled.filter(last)];
  const spots = new Map(inTurn.map((line) => [line, spotOf(line)]));
  return lines.map((line) => spots.get(line) ?? null);
}

/**
 * The label spot of each of `lines`, left to right, counting every line
 * drawn at a card: connections, lines to unknown systems and to a folded
 * group card. A card's lines in meet at its left and its lines out at its
 * right, so two labels sent to the same side of a card would sit on top of
 * each other: those stay in their lines' middles. The middles of arcs beside
 * a column are level with each other, with no room for a second label. So
 * those have theirs next to the card they leave, one under the other (#688 D25).
 */
function labelsAtEnds(cards: Cards, lines: Bare[]): (LabelSpot | null)[] {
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
    return labelSpot(ends, alone ? end : null);
  });
}

/** How many times each of `keys` comes up. */
function tally(keys: string[]): Map<string, number> {
  const counts = new Map<string, number>();
  for (const k of keys) counts.set(k, (counts.get(k) ?? 0) + 1);
  return counts;
}
