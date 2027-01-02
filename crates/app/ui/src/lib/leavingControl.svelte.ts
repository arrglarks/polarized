import {
  fallbackTarget,
  focusIfLost,
  FocusFallback,
  heldControl,
  type Focusable,
  type Leaving,
  type Places,
} from "./focusFallback";

/**
 * Keeps focus when a control goes away by itself, as the home controls do
 * when this member stops being a manager (ADR 0018): if `control` has focus
 * when `shown` turns false, focus goes to `next` (ADR 0016 rule 21). Call it
 * while a component is set up.
 */
export function keepFocusWhenHidden(
  shown: () => boolean,
  control: () => Leaving | null | undefined,
  next: () => Focusable | null | undefined,
) {
  const fallback = new FocusFallback();
  // Before the DOM changes: the control is still there, with its focus.
  $effect.pre(() => {
    if (shown()) return;
    const leaving = control();
    if (leaving) fallback.leaving(leaving, { next: next() });
  });
  $effect(() => {
    if (!shown()) fallback.settle();
  });
}

/**
 * Keeps focus when an update takes away one of the controls in `place`, or
 * hides it (`hidden`): if that one had focus, focus goes to `next` (ADR 0016
 * rule 21), which gets the control. `changed` reads the state whose changes
 * can take a control away. Call it while a component is set up.
 */
export function keepFocusAfter(
  changed: () => unknown,
  place: () => Element | null | undefined,
  next: (left: Element) => Focusable | null | undefined,
) {
  let held: unknown = null;
  // Before the DOM changes: the control is still there, with its focus.
  $effect.pre(() => {
    changed();
    const from = place();
    held = from ? heldControl(from) : null;
  });
  $effect(() => {
    changed();
    const left = held;
    held = null;
    if (!(left instanceof Element) || (left.isConnected && !left.closest("[hidden]"))) return;
    // A hidden one still has focus until the browser next draws the page.
    if (left === document.activeElement) next(left)?.focus();
    else focusIfLost(next(left));
  });
}

/**
 * Keeps focus in a list whose lines go and change places by themselves. If
 * it was on a control in a line that goes, it moves to the `control` of the
 * next line, of the previous one, or else to the `heading` (ADR 0016 rule
 * 21); in a line that only moved, it stays. `control` also gets what had
 * focus, or was pressed, in the line that goes. `changed` reads the state the
 * lines are drawn from. Call it while a component is set up.
 */
export function keepFocusInList(
  changed: () => unknown,
  list: () => Element | null | undefined,
  control: (line: Element, held: Element) => Focusable | null,
  heading: () => Focusable | null | undefined,
) {
  let left: { line: Element; focused: Element | null; places: Places } | null = null;
  // Before the DOM changes: the line is still there, with its focus.
  $effect.pre(() => {
    changed();
    left = null;
    const from = list();
    // Not always an `HTMLElement`: a press can land on an icon's drawing.
    const held = from ? heldControl(from) : null;
    if (!(held instanceof Element)) return;
    const line = held.closest("li");
    if (!line) return;
    const of = (other: Element | null) => (other ? control(other, held) : null);
    const [next, previous] = [of(line.nextElementSibling), of(line.previousElementSibling)];
    const focused = held === document.activeElement ? document.activeElement : null;
    left = { line, focused, places: { next, previous, container: heading() } };
  });
  $effect(() => {
    changed();
    if (!left) return;
    const { line, focused, places } = left;
    left = null;
    if (!line.isConnected) focusIfLost(fallbackTarget(places));
    // A browser drops focus from an element that is moved.
    else if (focused instanceof HTMLElement) focusIfLost(focused);
  });
}
