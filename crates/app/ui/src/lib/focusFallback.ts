// The focus fallback (ADR 0016 rule 21, spec #316 §2.4): focus never falls
// to `body`. When the focused element disappears or a surface closes, focus
// goes to the first of these places still on the page.
//
// It reads only a few properties, so it can be tested with plain objects.

/** Somewhere focus can go. */
export interface Focusable {
  readonly isConnected: boolean;
  focus(options?: FocusOptions): void;
}

/** An element that is about to leave, and may hold focus. */
export interface Leaving extends Focusable {
  contains(other: unknown): boolean;
}

/** The page the fallback watches: `document` in the app. */
export interface FocusPage {
  readonly activeElement: unknown;
  readonly body: unknown;
}

type Place = Focusable | null | undefined;

/** The id of the map canvas, the fallback of last resort. */
export const CANVAS_ID = "map-canvas";

/**
 * The last place focus can go: the map canvas, or else the main area when
 * no map is showing. Both take focus from code only (`tabindex="-1"`).
 */
export function canvas(): HTMLElement | null {
  return document.getElementById(CANVAS_ID) ?? document.querySelector("main");
}

/** An element whose ancestors `nearestContainer` reads. */
export interface Nested {
  readonly parentElement: (Nested & ContainerLike) | null;
}

/** An ancestor that may take focus: one with a `tabindex`. */
interface ContainerLike extends Focusable {
  hasAttribute(name: string): boolean;
}

/**
 * `opener`'s nearest surviving container, for `Places.openerContainer`:
 * of its ancestors now that take focus (a `tabindex`, as a panel's card
 * or the canvas has), the nearest still on the page when it is used.
 */
export function nearestContainer(opener: Nested): Focusable {
  const chain: ContainerLike[] = [];
  for (let el = opener.parentElement; el; el = el.parentElement) {
    if (el.hasAttribute("tabindex")) chain.push(el);
  }
  return firstOf(...chain.map((el) => () => el));
}

/**
 * One place made of several, tried in order: the first of `places` still
 * on the page. Each is looked up when used, so a place that appears later
 * (a card shown after a push) counts.
 */
export function firstOf(...places: (() => Focusable | null | undefined)[]): Focusable {
  const first = () => places.map((p) => p()).find((p) => !!p && p.isConnected);
  return {
    get isConnected() {
      return first() !== undefined;
    },
    focus(options) {
      first()?.focus(options);
    },
  };
}

/**
 * Where focus may go, in rule 21's order. Leave out any that don't apply.
 * For an item removed from a list: `next`, `previous`, then the list's
 * `container` or heading. For a closed surface: the `opener`, then the
 * opener's nearest surviving container (a menu's toggle, a panel's card,
 * or the canvas).
 */
export interface Places {
  next?: Place;
  previous?: Place;
  container?: Place;
  opener?: Place;
  openerContainer?: Place;
}

/** The first of `places`, in rule 21's order, still on the page. */
export function fallbackTarget(places: Places): Focusable | undefined {
  const order = [
    places.next,
    places.previous,
    places.container,
    places.opener,
    places.openerContainer,
  ];
  return order.find((p): p is Focusable => !!p && p.isConnected);
}

/**
 * The control in `origin` that has focus, or `null`. While focus is on
 * `body`, that is the one pressed last: WebKit doesn't focus a clicked
 * button.
 */
export function heldControl(
  origin: { contains(other: unknown): boolean },
  page: FocusPage = document,
  pressed: () => unknown = () => lastPressed,
): unknown {
  const control = lost(page) ? pressed() : page.activeElement;
  return origin.contains(control) ? control : null;
}

/** The target of the window's latest pointer press. */
let lastPressed: unknown = null;
if (typeof document !== "undefined") {
  document.addEventListener("pointerdown", (e) => (lastPressed = e.target), { capture: true });
}

/**
 * Moves focus to the fallback once a focused element has gone. Call
 * `leaving` before the action that may remove the element, then `settle`
 * after each DOM update. Focus moves only if the element had focus when it
 * left and focus has since fallen to `body`; `cancel` drops the plan, as
 * when the action failed and the element stays.
 *
 * While focus is on `body`, a pointer press on a control in the element
 * counts as focus there: WebKit doesn't focus a clicked button, so after a
 * mouse press on a menu's verb focus would otherwise stay on `body`.
 */
export class FocusFallback {
  private plan: { origin: Leaving; places: Places } | null = null;

  constructor(
    private readonly page: FocusPage = document,
    /** The target of the window's latest pointer press. */
    private readonly pressed: () => unknown = () => lastPressed,
  ) {}

  /** `origin` may be about to go; plans where focus goes if it had it. */
  leaving(origin: Leaving, places: Places) {
    const had = heldControl(origin, this.page, this.pressed);
    this.plan = had ? { origin, places } : null;
  }

  /** After a DOM update: moves focus if the planned-for element has gone. */
  settle() {
    const plan = this.plan;
    if (!plan || plan.origin.isConnected) return;
    this.plan = null;
    if (!this.lost()) return;
    fallbackTarget(plan.places)?.focus();
  }

  cancel() {
    this.plan = null;
  }

  /** Focus is nowhere: on `body`, or on nothing. */
  private lost(): boolean {
    return lost(this.page);
  }
}

/** Focuses the first of `places` still on the page, if focus is nowhere. */
export function focusIfLost(...places: Place[]) {
  if (lost(document)) firstOf(...places.map((p) => () => p)).focus();
}

function lost(page: FocusPage): boolean {
  return page.activeElement === null || page.activeElement === page.body;
}

/**
 * Focuses what `find` returns once it is on the page and can take focus,
 * trying once a frame for up to `tries` frames. A Svelte Flow card is
 * hidden until it has been measured, so it can't take focus at once.
 * Stops early if focus moves anywhere but `body` meanwhile: the user
 * has put it somewhere.
 */
export function focusOnceShown(
  find: () => Focusable | null | undefined,
  page: FocusPage = document,
  frame: (run: () => void) => void = requestAnimationFrame,
  tries = 30,
) {
  const start = page.activeElement;
  const attempt = (left: number) => {
    const active = page.activeElement;
    if (active !== start && !lost(page)) return;
    const target = find();
    if (target?.isConnected) {
      target.focus();
      if (page.activeElement === target) return;
    }
    if (left > 1) frame(() => attempt(left - 1));
  };
  frame(() => attempt(tries));
}
