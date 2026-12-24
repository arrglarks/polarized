import { FocusFallback, type Focusable, type Leaving } from "./focusFallback";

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
