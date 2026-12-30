// Plays the map's updates on the page (#688 section 7): `Motion` says what
// shows at each moment, and this asks it once a frame while anything moves.
// The cards and lines read it from here, so that Svelte Flow, whose cards
// are in their new places from the start, needn't work them out each frame.

import { createContext } from "svelte";
import { Motion, type Moment, type Scene, type ShownLine } from "./motion";
import type { LabelSpot, LineRoute } from "./picture";

/** The page's clock, frames and timers. */
export interface Stage {
  now(): number;
  frame(run: () => void): number;
  cancelFrame(handle: number): void;
  after(ms: number, run: () => void): number;
  cancelAfter(handle: number): void;
  /** Whether the system's "reduce motion" is on (#688 D43). */
  reducedMotion(): boolean;
}

const page: Stage = {
  now: () => performance.now(),
  frame: (run) => requestAnimationFrame(run),
  cancelFrame: (handle) => cancelAnimationFrame(handle),
  after: (ms, run) => window.setTimeout(run, ms),
  cancelAfter: (handle) => clearTimeout(handle),
  reducedMotion: () => matchMedia("(prefers-reduced-motion: reduce)").matches,
};

/** How a line is drawn now. */
export interface DrawnLine {
  route: LineRoute;
  label: LabelSpot | null;
  /** From 0 to 1, on top of whatever else dims it. */
  opacity: number;
  labelOpacity: number;
}

export class Playback {
  readonly #stage: Stage;
  #motion: Motion | null = null;
  #moving = $state.raw<Moment | null>(null);
  #marked = $state.raw<ReadonlySet<string>>(new Set());
  readonly #lines: ReadonlyMap<string, ShownLine> = $derived(
    new Map(this.#moving?.lines.map((l) => [l.id, l])),
  );
  #frame: number | null = null;
  #timer: number | null = null;

  constructor(stage: Stage = page) {
    this.#stage = stage;
  }

  /** What shows now, while an update plays; `null` while nothing moves. */
  get moving(): Moment | null {
    return this.#moving;
  }

  /** The IDs of the cards and lines marked as new. */
  get marked(): ReadonlySet<string> {
    return this.#marked;
  }

  /** Line `id` as it is drawn now. At rest that is as `placed` says. */
  line(id: string, placed: { route: LineRoute; label: LabelSpot | null }): DrawnLine {
    return this.#lines.get(id) ?? { ...placed, opacity: 1, labelOpacity: 1 };
  }

  /** Shows `scene` with nothing playing or marked: a map just opened, or one
   * arranged in another way. */
  show(scene: Scene): void {
    this.#motion = Motion.still(scene);
    this.#draw();
  }

  /** The map has become `scene`: plays the way there. */
  update(scene: Scene): void {
    if (this.#motion === null) return this.show(scene);
    this.#motion = this.#motion.update(scene, this.#stage.now(), {
      reducedMotion: this.#stage.reducedMotion(),
    });
    this.#draw();
  }

  /** Ends it, as when the map leaves the page. */
  stop(): void {
    if (this.#frame !== null) this.#stage.cancelFrame(this.#frame);
    if (this.#timer !== null) this.#stage.cancelAfter(this.#timer);
    this.#frame = this.#timer = null;
  }

  /** Shows this moment, and plans the next frame and when marks end. */
  #draw(): void {
    const motion = this.#motion!;
    const now = this.#stage.now();
    const moment = motion.at(now);
    const moves = now < motion.movesUntil;
    this.#moving = moves ? moment : null;
    if (!sameIds(moment.marked, this.#marked)) this.#marked = moment.marked;
    this.stop();
    if (moves) this.#frame = this.#stage.frame(() => this.#draw());
    const change = motion.marksChange(now);
    if (change < Infinity) this.#timer = this.#stage.after(change - now, () => this.#draw());
  }
}

function sameIds(a: ReadonlySet<string>, b: ReadonlySet<string>): boolean {
  return a.size === b.size && [...a].every((id) => b.has(id));
}

/**
 * Puts the cards on `canvas` where `moving` has them: each is in its place
 * in the picture (`placed`) already, and is shifted from there. `null` puts
 * them all back. It writes to the elements itself, as handing Svelte Flow
 * every card anew each frame would have it work out all lines again.
 */
export function placeCards(
  canvas: ParentNode,
  placed: readonly { id: string; position: { x: number; y: number } }[],
  moving: Moment["cards"] | null,
): void {
  const places = new Map(placed.map((n) => [n.id, n.position]));
  for (const card of canvas.querySelectorAll<HTMLElement>(".svelte-flow__node")) {
    const id = card.dataset.id!;
    const [at, place] = [moving?.[id], places.get(id)];
    const shift = at && place && (at.x !== place.x || at.y !== place.y);
    card.style.translate = shift ? `${at.x - place.x}px ${at.y - place.y}px` : "";
    if (at && at.opacity < 1) card.style.setProperty("--opacity", String(at.opacity));
    // One that is still in the page when it has gone from the moment has faded.
    else if (moving && !at) card.style.setProperty("--opacity", "0");
    else card.style.removeProperty("--opacity");
    card.toggleAttribute("data-under", at?.under === true);
  }
}

/** The map view's playback, for its lines. */
export const [getPlayback, setPlayback] = createContext<Playback>();
