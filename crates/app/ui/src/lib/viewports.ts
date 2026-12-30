// Pan and zoom are the user's: the map is fitted to the window only the
// first time a map is shown, and after that the view moves only by the
// fit-view button or the "centre on my character" button (#271). It never
// moves by itself, not even on a jump. The one exception is a change of the
// tree direction (#447), which moves every card: the map is then fitted
// once, and every other map when it next shows.
// Each map keeps its own viewport while the app runs, so switching maps
// doesn't carry one map's pan and zoom over to another.
//
// A viewport here is the map area's: measured from its left edge, whether
// or not a side panel covers that edge. The canvas starts where a panel on
// the left ends, so its own viewport is off by the panel's width
// (`PannedView`), and the cards stay where they are on screen as the panel
// comes and goes.
import type { FitViewOptions, Viewport } from "@xyflow/svelte";
import type { MapId } from "./bindings";

/** How the map is fitted, first time and by the button: never past 1:1. */
export const FIT_VIEW: FitViewOptions = { maxZoom: 1 };

export class Viewports {
  #byMap = new Map<MapId, Viewport>();

  get(mapId: MapId): Viewport | undefined {
    return this.#byMap.get(mapId);
  }

  remember(mapId: MapId, viewport: Viewport): void {
    this.#byMap.set(mapId, { ...viewport });
  }

  /** `mapId` is fitted again when it next shows. */
  forget(mapId: MapId): void {
    this.#byMap.delete(mapId);
  }

  /** Every map is fitted again when it next shows. */
  forgetAll(): void {
    this.#byMap.clear();
  }
}

/**
 * One map's pan and zoom, seen from a canvas whose left edge is `inset` px
 * into the map area.
 */
export class PannedView {
  readonly #viewport: Viewport;
  readonly #inset: number;

  /** `viewport` as set on a canvas at `inset`. */
  constructor(viewport: Viewport, inset = 0) {
    this.#viewport = viewport;
    this.#inset = inset;
  }

  /**
   * The viewport for a canvas at `inset`. At the inset it was set on it is
   * exactly what was set, with no rounding: Svelte Flow takes any other
   * number as a move of its own, which would cut a pan short.
   */
  at(inset: number): Viewport {
    if (inset === this.#inset) return this.#viewport;
    return { ...this.#viewport, x: this.#viewport.x + this.#inset - inset };
  }
}

/** The pointer of a pan or pinch in progress, in px from the canvas's edge,
 * and the spot on the map it holds. */
type Grab = [pointer: [x: number, y: number], ...rest: unknown[]];

/** The element d3-zoom, under Svelte Flow, keeps a pan in progress on. */
export type PanSurface = {
  __zooming?: Partial<Record<"mouse" | "touch0" | "touch1", Grab>>;
};

/**
 * Tells a pan in progress on `surface` that the canvas's left edge has moved
 * `by` px into the map area. d3-zoom measures the pointer from that edge and
 * only at its next move, so a viewport set before then would have it hold
 * another spot, and the map would jump by `by`. Call it before the viewport
 * is set. It reaches into d3-zoom, which has no way to say this.
 */
export function keepGrab(surface: PanSurface | null, by: number): void {
  const pan = surface?.__zooming;
  for (const grab of [pan?.mouse, pan?.touch0, pan?.touch1]) {
    if (grab) grab[0] = [grab[0][0] - by, grab[0][1]];
  }
}

/** The app's one store, kept for as long as the window is open. */
export const viewports = new Viewports();
