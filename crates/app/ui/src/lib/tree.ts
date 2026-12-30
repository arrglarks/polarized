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
  type Box,
  type LabelEnd,
} from "./labelSpot";
import { layout, type TreeDirection } from "./layout";
import {
  CARD,
  groupCardId,
  systemCardId,
  unknownCardId,
  unknownKey,
  type LabelSpot,
  type Picture,
  type PictureLine,
  type Point,
  type ShownMap,
} from "./picture";

/** A line before it has a route and a label spot. */
type Bare = Pick<PictureLine, "id" | "source" | "target" | "dashed"> & { labelled: boolean };

type Cards = ReadonlyMap<string, Point>;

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
  const cards = new Map([
    ...map.systems.map((s) => [systemCardId(s.id), laid.positions[s.id]] as const),
    ...groups.map((g) => [groupCardId(g.hub), laid.positions[-g.hub]] as const),
    ...unknowns.map((u) => [unknownCardId(u), laid.unknowns[unknownKey(u)]] as const),
  ]);
  const connections = new Set(map.connections.map((c) => c.id));
  const lines: Bare[] = [
    ...laid.edges
      .filter((e) => connections.has(e.id))
      .map((e) => ({
        id: e.id,
        source: systemCardId(e.source),
        target: systemCardId(e.target),
        dashed: e.crossLink,
        labelled: true,
      })),
    ...groups.map(({ hub }) => ({
      id: groupCardId(hub),
      source: systemCardId(hub),
      target: groupCardId(hub),
      dashed: false,
      labelled: false,
    })),
    ...unknowns.map((u) => ({
      id: unknownCardId(u),
      source: systemCardId(u.system),
      target: unknownCardId(u),
      dashed: false,
      labelled: true,
    })),
  ];
  const labels = direction === "top-to-bottom" ? labelsAbove(cards, lines) : labelsAtEnds(cards, lines);
  return {
    cards,
    lines: lines.map(({ labelled: _, ...line }, i) => ({
      ...line,
      route: bezier(endsOf(line, cards, direction, OFF_CARD)),
      label: labels[i],
    })),
  };
}

/** How far off its cards' edges a line starts and ends, in px. */
const OFF_CARD = 1;

/** Where `line` leaves its source and arrives at its target: in the middle
 * of their sides, `off` px outside them. */
function endsOf(
  line: Pick<PictureLine, "source" | "target">,
  cards: Cards,
  direction: TreeDirection,
  off: number,
): Ends {
  const [from, to] = [cards.get(line.source)!, cards.get(line.target)!];
  if (direction === "top-to-bottom") {
    const across = CARD.width / 2;
    return {
      source: { x: from.x + across, y: from.y + CARD.height + off },
      sourceSide: "bottom",
      target: { x: to.x + across, y: to.y - off },
      targetSide: "top",
    };
  }
  const down = CARD.height / 2;
  return {
    source: { x: from.x + CARD.width + off, y: from.y + down },
    sourceSide: "right",
    target: { x: to.x - off, y: to.y + down },
    targetSide: "left",
  };
}

/**
 * The label spot of each of `lines`, top to bottom. A label can be a little
 * wider than a card, so two in their lines' middles would overlap in a
 * hub's fan: each goes above its line's lower card instead, past the hub's
 * badge there, where siblings are far enough apart for it. Only one line of
 * the tree comes in there; any other line (a cross-link, or a second
 * connection between the same two systems) gets a spot clear of the cards
 * and of the labels already placed.
 */
function labelsAbove(cards: Cards, lines: Bare[]): (LabelSpot | null)[] {
  // Each card, with the label above it, which sticks out on both sides.
  const out = (LABEL_BOX.width - CARD.width) / 2;
  const taken = [...cards.values()].map(({ x, y }): Box => [
    x - out,
    y - LABEL_GAP - LABEL_BOX.height,
    x + CARD.width + out,
    y + CARD.height,
  ]);
  const above = new Set<string>();
  return lines.map((line) => {
    if (!line.labelled) return null;
    if (!line.dashed && !above.has(line.target)) {
      above.add(line.target);
      const to = cards.get(line.target)!;
      return centred({
        x: to.x + CARD.width / 2,
        y: to.y - LABEL_GAP - LABEL_BOX.height / 2,
      });
    }
    // Measured from the cards' edges, not from where the line is drawn.
    const spot = clearSpot(endsOf(line, cards, "top-to-bottom", 0), taken);
    taken.push(labelBox(spot));
    return centred(spot);
  });
}

/**
 * The label spot of each of `lines`, left to right, counting every line
 * drawn at a card: connections, lines to unknown systems and to a folded
 * group card. A card's lines in meet at its left and its lines out at its
 * right, so two labels sent to the same side of a card would sit on top of
 * each other: those stay in their lines' middles.
 */
function labelsAtEnds(cards: Cards, lines: Bare[]): (LabelSpot | null)[] {
  const linesAt = tally(lines.flatMap((l) => [l.source, l.target]));
  const fewer = (line: Bare): LabelEnd => {
    const source = linesAt.get(line.source)!;
    const target = linesAt.get(line.target)!;
    return source < target ? "source" : target < source ? "target" : null;
  };
  const side = (line: Bare, end: "source" | "target") => `${line[end]} ${end}`;
  const labelsAt = tally(
    lines.flatMap((line) => {
      const end = line.labelled ? fewer(line) : null;
      return end === null ? [] : [side(line, end)];
    }),
  );
  return lines.map((line) => {
    if (!line.labelled) return null;
    const end = fewer(line);
    const alone = end !== null && labelsAt.get(side(line, end)) === 1;
    return labelSpot(endsOf(line, cards, "left-to-right", OFF_CARD), alone ? end : null);
  });
}

/** How many times each of `keys` comes up. */
function tally(keys: string[]): Map<string, number> {
  const counts = new Map<string, number>();
  for (const k of keys) counts.set(k, (counts.get(k) ?? 0) + 1);
  return counts;
}
