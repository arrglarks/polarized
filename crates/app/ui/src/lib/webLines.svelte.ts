// What is different about lines while the map is drawn as the web (#688
// section 4): the gaps, the glow of the one pointed at, and short labels. The
// tree has none of these. The lines read it from the context.

import { createContext } from "svelte";
import type { ConnectionPath, MapEdge } from "./flow";
import { gapsIn, type LineLook } from "./gaps";
import { svgPath, type LineRoute } from "./picture";
import { lineLabel, shortLabel } from "./wormhole";

export class WebLines {
  readonly #shown: () => boolean;
  readonly #edges: () => readonly MapEdge[];
  /** The path of each line that has a gap, by its ID. */
  readonly #broken: ReadonlyMap<string, string> = $derived.by(() => {
    if (!this.#shown()) return new Map();
    const edges = new Map(this.#edges().map((e) => [e.id, e]));
    const lines = [...edges.values()].map(({ id, source, target, data }) => ({ id, source, target, route: data!.route }));
    const parts = gapsIn(lines, (id) => lookOf(edges.get(id)!));
    return new Map([...parts].map(([id, routes]) => [id, routes.map(svgPath).join(" ")]));
  });

  /** `shown` says whether the map is drawn as the web, and `edges` with what lines. */
  constructor({ shown, edges }: { shown: () => boolean; edges: () => readonly MapEdge[] }) {
    this.#shown = shown;
    this.#edges = edges;
  }

  /** Whether the line pointed at glows (#688 D21). */
  get glow(): boolean {
    return this.#shown();
  }

  /** The words of a line's label (#688 D23). */
  get label(): typeof lineLabel {
    return this.#shown() ? shortLabel : lineLabel;
  }

  /** The path to draw of line `id`, whose whole way is `route`: without its
   * gaps, which follow the picked route and what is outlined (#688 D20). */
  path(id: string, route: LineRoute): string {
    return this.#broken.get(id) ?? svgPath(route);
  }
}

/** How `edge` looks, as far as that decides about gaps. */
function lookOf(edge: MapEdge): LineLook {
  const classes = String(edge.class ?? "").split(" ");
  const [onRoute, outlined] = [classes.includes("on-route"), classes.includes("outlined")];
  return {
    type: edge.type!,
    highlighted: onRoute || outlined,
    imported: edge.type === "connection" && edge.data!.line.eve_scout_entry !== null,
    collapsed: edge.type === "connection" && edge.data!.collapsed,
    width: outlined ? 4 : onRoute ? 5 : ownWidth(edge),
  };
}

/** A line's own width, in px, as `MapView.svelte` styles it. */
function ownWidth(edge: MapEdge): number {
  if (edge.type === "deadEnds") return 6;
  const { reported } = edge.type === "unknown" ? edge.data!.unknown : (edge as ConnectionPath).data!.line;
  return { none: 2, Reduced: 3, Critical: 4 }[reported.mass?.mass ?? "none"];
}

/** The map view's, for its lines. */
export const [getWebLines, setWebLines] = createContext<WebLines>();
