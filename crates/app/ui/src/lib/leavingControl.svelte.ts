import {
  focusIfLost,
  FocusFallback,
  heldControl,
  type Focusable,
  type Leaving,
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
 * Keeps focus when an update takes away one of the controls in `place`: if
 * that one had focus, focus goes to `next` (ADR 0016 rule 21). `changed`
 * reads the state whose changes can take a control away. Call it while a
 * component is set up.
 */
export function keepFocusAfter(
  changed: () => unknown,
  place: () => Element | null | undefined,
  next: () => Focusable | null | undefined,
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
    if (held instanceof Element && !held.isConnected) focusIfLost(next());
    held = null;
  });
}
