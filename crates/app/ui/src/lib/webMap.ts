/** What the map view tells the web layout (#688): the map as shown, and what stands on its lines, with how wide that is. */
import type { ConnectionLine, DeadEnds, MapView, UnknownSystem } from "./bindings";
import { isConflicted } from "./conflict";
import type { DrawnMap } from "./flow";
import { signatureSize } from "./labelSpot";
import { leadingSignatures } from "./leadingSignature";
import { ALL_PARTS, type ShownParts } from "./lineParts";
import { systemCardId, unknownCardId } from "./picture";
import type { SignaturesInto } from "./web/signatures";
import type { WebMap, Written } from "./web/web";
import { shortLabel, type LineText } from "./wormhole";

/** A map with the hubs this screen has unfolded. */
export interface MapAndFolds {
  /** Without the unknown systems that have expired. */
  view: MapView;
  unfolded: ReadonlySet<number>;
}

/** The map as the web wants it: with nothing it doesn't use, so that a map whose
 * names or masses alone have changed is the same map to it. */
export function webMapOf({ view, unfolded }: MapAndFolds): WebMap {
  return {
    homes: view.homes,
    systems: view.systems.map(({ id }) => ({ id })),
    connections: view.connections.map(({ id, a, b, first_seen, a_wormhole, b_wormhole }) => ({
      id,
      a,
      b,
      first_seen,
      a_wormhole: { sig_id: a_wormhole.sig_id },
      b_wormhole: { sig_id: b_wormhole.sig_id },
    })),
    unknowns: view.unknowns.map(({ system, sig_id }) => ({ system, sig_id })),
    dead_ends: view.dead_ends.map(({ hub, systems }) => ({ hub, systems })),
    unfolded: [...unfolded].sort((p, q) => p - q),
  };
}

const NOTHING: Pick<MapView, "systems" | "connections" | "unknowns" | "dead_ends" | "kept_chains"> = {
  systems: [],
  connections: [],
  unknowns: [],
  dead_ends: [],
  kept_chains: [],
};

/**
 * What shows while the picture is still that of `was` and the map has become
 * `now` (#688 D28): the cards and lines of `was`, saying what they say in
 * `now`. What has gone says what it last did, and hubs are folded as they
 * were. Before the first picture `was` is `null`, and nothing shows.
 */
export function stillShown(was: MapAndFolds | null, now: MapAndFolds): MapAndFolds {
  const { systems, connections, unknowns, dead_ends, kept_chains } = was?.view ?? NOTHING;
  const sameSystems = (p: DeadEnds, q: DeadEnds) => String(p.systems) === String(q.systems);
  // What goes out of view goes dimmed (D46 of #745).
  const isOnMap = new Set(now.view.systems.map((s) => s.id));
  const going = kept_chains
    .map(({ systems, by }) => ({ systems: systems.filter((id) => !isOnMap.has(id)), by }))
    .filter((chain) => chain.systems.length > 0);
  return {
    view: {
      ...now.view,
      systems: latest(systems, now.view.systems, (s) => s.id),
      connections: latest(connections, now.view.connections, (c) => c.id),
      unknowns: latest(unknowns, now.view.unknowns, unknownCardId),
      // One that has other systems now would say how many there are.
      dead_ends: latest(dead_ends, now.view.dead_ends, (g) => g.hub, sameSystems),
      kept_chains: [...now.view.kept_chains, ...going],
    },
    unfolded: was?.unfolded ?? new Set(),
  };
}

/** Each of `was` as it is in `now`, or as it was if `now` doesn't have it (or
 * not as `goesOn` wants it). */
function latest<T>(was: T[], now: T[], idOf: (item: T) => unknown, goesOn = (_was: T, _now: T) => true): T[] {
  const byId = new Map(now.map((item) => [idOf(item), item]));
  return was.map((item) => {
    const newer = byId.get(idOf(item));
    return newer !== undefined && goesOn(item, newer) ? newer : item;
  });
}

/** The padding on a label's left and right, in px, as `MapView.svelte` styles it. */
const PADDING = 3;

/**
 * How wide each line's label is on the map at `now`, in px, by the line's ID.
 * A line with nothing to say isn't in it. `widthOf` measures a text.
 */
export function labelWidthsOf(
  { connections, unknowns }: { connections: readonly ConnectionLine[]; unknowns: readonly UnknownSystem[] },
  now: number,
  widthOf: (text: string) => number,
  parts: ShownParts = ALL_PARTS,
): Record<string, number> {
  const labels: [id: string, label: LineText | null][] = [
    ...connections.map((c) => [c.id, shortLabel(c, now, { conflict: isConflicted(c), parts })] as [string, LineText | null]),
    ...unknowns.map((u) => [unknownCardId(u), shortLabel(u, now, { parts })] as [string, LineText | null]),
  ];
  return Object.fromEntries(
    labels.flatMap(([id, label]) => (label === null ? [] : [[id, widthOf(textOf(label)) + 2 * PADDING]])),
  );
}

/**
 * The known signatures at both ends of each connection on the map (#806): each
 * by the card it leads into, the one to warp to from the other.
 */
export function signaturesIntoOf(map: Pick<DrawnMap, "systems" | "connections">): SignaturesInto {
  const signatureOf = leadingSignatures(map);
  return Object.fromEntries(map.connections.map(({ id, a, b }) => {
    const into = [[a, b], [b, a]].flatMap(([from, to]) => {
      const signature = signatureOf(id, from);
      return signature ? [[systemCardId(to), { ...signature, width: signatureSize(signature.text).width }]] : [];
    });
    return [id, Object.fromEntries(into)];
  }));
}

/** What stands on the lines of `map` at `now`, with only the `parts` that the
 * member has them show (#586). `widthOf` measures a label's text. */
export function writtenOn(
  map: Pick<DrawnMap, "systems" | "connections" | "unknowns">,
  { now, parts, widthOf = labelTextWidth }: { now: number; parts: ShownParts; widthOf?: (text: string) => number },
): Written {
  return {
    labelWidths: labelWidthsOf(map, now, widthOf, parts),
    signatures: parts.signature ? signaturesIntoOf(map) : {},
    choice: JSON.stringify(parts),
  };
}

/** A label's text as `LineLabelText.svelte` puts it together. */
function textOf({ mark, size, rest }: LineText): string {
  const facts = [size?.text, rest].filter(Boolean).join(" · ");
  return [mark, facts].filter(Boolean).join(" ");
}

let ruler: CanvasRenderingContext2D | null = null;

/**
 * How wide `text` is in a label on the page, in px. It is measured at the
 * weight a label has at end of life, the heaviest: time can make a label bold,
 * and it stays where it is then (#688 D23).
 */
export function labelTextWidth(text: string): number {
  ruler ??= document.createElement("canvas").getContext("2d")!;
  ruler.font = `600 10px ${getComputedStyle(document.body).fontFamily}`;
  return ruler.measureText(text).width;
}
