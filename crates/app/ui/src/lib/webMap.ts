/** What the map view tells the web layout (#688): the map as shown, and how wide its labels are. */
import type { ConnectionLine, MapView, UnknownSystem } from "./bindings";
import { isConflicted } from "./conflict";
import { unknownCardId } from "./picture";
import { isExpired } from "./unknown";
import type { WebMap } from "./web/web";
import { shortLabel, type LineText } from "./wormhole";

/**
 * `view` at `now` with the hubs in `unfolded` unfolded, as the web wants it:
 * without what has expired, and with nothing it doesn't use, so that a map
 * whose names or masses alone have changed is the same map to it.
 */
export function webMapOf(view: MapView, unfolded: ReadonlySet<number>, now: number): WebMap {
  return {
    homes: view.homes,
    systems: view.systems.map(({ id }) => ({ id })),
    connections: view.connections.map(({ id, a, b, a_wormhole, b_wormhole }) => ({
      id,
      a,
      b,
      a_wormhole: { sig_id: a_wormhole.sig_id },
      b_wormhole: { sig_id: b_wormhole.sig_id },
    })),
    unknowns: view.unknowns.filter((u) => !isExpired(u, now)).map(({ system, sig_id }) => ({ system, sig_id })),
    dead_ends: view.dead_ends.map(({ hub, systems }) => ({ hub, systems })),
    unfolded: [...unfolded].sort((p, q) => p - q),
  };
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
): Record<string, number> {
  const labels: [id: string, label: LineText | null][] = [
    ...connections.map((c) => [c.id, shortLabel(c, now, { conflict: isConflicted(c) })] as [string, LineText | null]),
    ...unknowns.map((u) => [unknownCardId(u), shortLabel(u, now)] as [string, LineText | null]),
  ];
  return Object.fromEntries(
    labels.flatMap(([id, label]) => (label === null ? [] : [[id, widthOf(textOf(label)) + 2 * PADDING]])),
  );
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
