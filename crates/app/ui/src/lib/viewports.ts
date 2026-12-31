// Pan and zoom are the user's: the map is fitted to the window only the
// first time a map is shown, and after that the view moves only by the
// fit-view button, the "centre on my character" button (#271), or one that
// centres on another system, as a kill warning has (#507). It moves by itself in four cases only. A change of the layout or the tree direction
// (#688 D55, #447) moves every card: the map is then fitted once, and every
// other map when it next shows. A map that has mostly changed since it last
// showed can be drawn from scratch as a web when it opens, and is then fitted
// too (#688 D33). And when an update moves cards, the view moves along with one
// of them, so that it stays where it is on screen (#688 D42, D44; `motion.ts`
// says which). That never changes the zoom. And with auto-centre on (#730), it
// centres on the followed character when that character's system changes, when
// another becomes the followed one, when its card comes back on the canvas and
// when a map opens (`centring.svelte.ts`).
// Without that, a jump never moves the view to the character.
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
import { middleOf, type Point } from "./picture";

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

  /** The view once a card that has moved `by`, in px on the map, is where it
   * was on screen again. */
  movedBy(by: Point): PannedView {
    const { x, y, zoom } = this.#viewport;
    return new PannedView({ x: x - by.x * zoom, y: y - by.y * zoom, zoom }, this.#inset);
  }

  /** The point on the map in the middle of a canvas of this size at `inset`. */
  middle(canvas: { width: number; height: number }, inset: number): Point {
    const { x, y, zoom } = this.at(inset);
    return { x: (canvas.width / 2 - x) / zoom, y: (canvas.height / 2 - y) / zoom };
  }
}

/** The viewport of a canvas of this size that has the card at `card` in its
 * middle. */
export function centredOn(card: Point, canvas: { width: number; height: number }, zoom: number): Viewport {
  const { x, y } = middleOf(card);
  return { x: canvas.width / 2 - x * zoom, y: canvas.height / 2 - y * zoom, zoom };
}

/** The pointer of a pan or pinch in progress, in px from the canvas's edge,
 * and the spot on the map it holds. */
type Grab = [pointer: [x: number, y: number], ...rest: unknown[]];

/** The element d3-zoom, under Svelte Flow, keeps a pan in progress on. */
export type PanSurface = {
  __zooming?: Partial<Record<"mouse" | "touch0" | "touch1", Grab>> & {
    /** Whether the mouse has moved since it was pressed. */
    moved?: boolean;
    /** Set for a moment after each turn of the wheel. */
    wheel?: unknown;
  };
  /** The pans and zooms that run on by themselves, such as a button's. */
  __transition?: object;
};

/**
 * Whether the user is moving the map on `surface` right now: with a drag, a
 * pinch or the wheel, or with a button or double-click whose movement still
 * runs. A viewport set meanwhile would cut that short. A press alone, as in a
 * click, isn't a move. Svelte Flow's own events come too late for this: a
 * button's pan has none, and a double-click's comes a frame after it.
 */
export function inHand(surface: PanSurface | null): boolean {
  const { __zooming: pan, __transition: runs } = surface ?? {};
  return !!(runs || pan?.moved || pan?.wheel || pan?.touch0);
}

/** Whether the user has the map on `surface` in hand itself: from the press of
 * a drag or pinch until they let go, or with the wheel. */
export function held(surface: PanSurface | null): boolean {
  const pan = surface?.__zooming;
  return !!(pan?.mouse || pan?.touch0 || pan?.wheel);
}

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
