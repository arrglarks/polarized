// Centring the map on a card: by a click, or by itself with auto-centre on
// (GLOSSARY.md, #730). This says when, and `MapView.svelte` pans.

import type { Viewport } from "@xyflow/svelte";
import { Choice } from "./choice.svelte";
import { page, type Stage } from "./playback.svelte";

/** Whether auto-centre is on: one switch for every map of this installation.
 * The centre button switches it. */
export const autoCentre = new Choice<"on" | "off">({
  key: "polarized.autoCentre",
  label: "Auto-centre",
  options: [
    { value: "on", label: "On" },
    { value: "off", label: "Off" },
  ],
  initial: "off",
});

/** How long a pan to a card takes, in ms: brief, so it reads as a move. */
const PAN_MS = 300;

/** How far from the middle of the canvas a card can be, in px on screen, and
 * still count as there. */
const TOLERANCE = 4;

/** The canvas, as far as centring goes. */
export interface CentredView {
  /** The viewport that has `card` in the middle, in its final place should an
   * update be playing; `null` if it isn't on the canvas. */
  aim(card: string, zoom: number): Viewport | null;
  viewport(): Viewport;
  /** Whether the canvas is there, and fitted if it is to be fitted first. */
  ready(): boolean;
  /** Whether the user is dragging, pinching or using the wheel, a press included. */
  held(): boolean;
  /** Whether the map is held, or a pan or zoom still runs. */
  inHand(): boolean;
  /** Whether an update of the map is playing, which can move the view. */
  moving(): boolean;
  /** Pans in `ms`, at once if that is 0. `level` keeps the zoom the same on the
   * way too. Whether it got there: not if anything else moved the map. */
  pan(to: Viewport, how: { ms: number; level: boolean }): Promise<boolean>;
}

/** What the map shows, for auto-centre. */
export interface Shown {
  /** Whether auto-centre is on. */
  on: boolean;
  /** The followed character and its card, if that is on the canvas. */
  followed: { card: string; name: string } | null;
  /** Another number for each canvas: a rebuilt one counts as a map that opens. */
  canvas: number;
  /** Whether there is no picture to show yet. */
  empty: boolean;
}

interface Goal {
  card: string;
  /** Whether auto-centre set it, and not a click. */
  auto: boolean;
  ms: number;
  /** Whether the pan is done. It stays the goal until the map is at rest. */
  arrived: boolean;
}

export class Centring {
  readonly #view: CentredView;
  readonly #stage: Pick<Stage, "frame" | "cancelFrame" | "reducedMotion">;
  /** The card it is on its way to, or waits to go to. */
  #goal: Goal | null = $state.raw(null);
  /** The pan that runs. */
  #running: { goal: Goal; to: Viewport } | null = null;
  #frame: number | null = null;
  #canvas: number | null = null;
  /** Whether the map has opened and not shown any cards yet. */
  #opens = true;
  /** The followed character and its system as last shown. */
  #followed: Shown["followed"] = null;

  constructor(view: CentredView, stage: Pick<Stage, "frame" | "cancelFrame" | "reducedMotion"> = page) {
    this.#view = view;
    this.#stage = stage;
  }

  /** Whether `card` is in the middle of the canvas, or on its way there. */
  inMiddle(card: string): boolean {
    if (this.#goal?.card === card) return true;
    return this.#off(card) <= TOLERANCE;
  }

  /** Centres on `card` now, by a click. */
  centreOn(card: string): void {
    this.#goal = { card, auto: false, ms: PAN_MS, arrived: false };
    this.#pan();
  }

  /** The map shows, or something about it has changed. */
  shows({ on, followed, canvas, empty }: Shown): void {
    if (canvas !== this.#canvas) {
      this.#canvas = canvas;
      this.#opens = true;
      this.#followed = null;
      // They went with the old canvas.
      this.#goal = this.#running = null;
    }
    const was = this.#followed;
    this.#followed = followed;
    if (this.#goal?.auto && (!on || this.#goal.card !== followed?.card)) this.#goal = null;
    if (on && followed !== null && (was?.card !== followed.card || was.name !== followed.name)) {
      const ms = this.#opens || this.#stage.reducedMotion() ? 0 : PAN_MS;
      this.#goal = { card: followed.card, auto: true, ms, arrived: false };
      this.#wait();
    }
    if (!empty) this.#opens = false;
  }

  /** The canvas has moved its view: in a pan of ours, or by the user, and then
   * it stays there. */
  viewMoved(): void {
    if (this.#running === null && this.#goal?.arrived) this.#goal = null;
  }

  /** Ends it, as when the map leaves the page. */
  stop(): void {
    this.#goal = this.#running = null;
    if (this.#frame !== null) this.#stage.cancelFrame(this.#frame);
    this.#frame = null;
  }

  /** Looks again in the next frame. By then the page has all of an update: the
   * canvas's new size, and where the view was taken along with a card. */
  #wait(): void {
    this.#frame ??= this.#stage.frame(() => {
      this.#frame = null;
      this.#look();
    });
  }

  #look(): void {
    const goal = this.#goal;
    if (goal === null) return;
    if (!this.#view.ready() || this.#view.inHand() || (goal.arrived && this.#view.moving())) return this.#wait();
    if (goal.arrived && this.#off(goal.card) < 0.5) this.#goal = null;
    else this.#pan();
  }

  #pan(): void {
    const goal = this.#goal!;
    // A pan that runs can be zoomed out for a moment.
    const { zoom } = this.#running?.to ?? this.#view.viewport();
    const to = this.#view.aim(goal.card, zoom);
    if (to === null) {
      this.#goal = null;
      return;
    }
    const run = (this.#running = { goal, to });
    void this.#view.pan(to, { ms: goal.ms, level: goal.auto }).then((there) => {
      if (this.#running !== run) return;
      this.#running = null;
      if (this.#goal === goal) this.#ended(goal, to, there);
    });
  }

  #ended(goal: Goal, to: Viewport, there: boolean): void {
    const aim = this.#view.aim(goal.card, to.zoom);
    // A panel that comes or goes cuts a pan short too, and moves the middle.
    const elsewhere = aim !== null && apart(aim, to) > 0;
    if (there || elsewhere || (goal.auto && this.#view.held())) {
      this.#goal = { ...goal, arrived: there && !elsewhere };
      this.#wait();
    } else this.#goal = null;
  }

  /** How far `card` is from the middle, in px on screen. */
  #off(card: string): number {
    const now = this.#view.viewport();
    const aim = this.#view.aim(card, now.zoom);
    return aim === null ? Infinity : apart(aim, now);
  }
}

function apart(p: Viewport, q: Viewport): number {
  return Math.hypot(p.x - q.x, p.y - q.y);
}
