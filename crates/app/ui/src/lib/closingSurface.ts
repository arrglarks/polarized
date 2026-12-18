// A surface that closes (a disclosure menu now; a panel can provide one
// too) tells what is open in it first (rule 5): an editable field being
// edited commits, a follow-up question cancels. The surface provides itself
// as Svelte context; what is inside registers a hook while it is mounted.

import { getContext, setContext } from "svelte";

export interface ClosingSurface {
  /** Runs `hook` when the surface closes; returns what unregisters it.
   * A hook that returns a field's commit holds the surface open until it
   * lands, and keeps it open if it fails (`false`), with the error shown. */
  onClosing(hook: () => void | Promise<boolean>): () => void;
}

const KEY = Symbol("closing surface");

/** Call during a surface's component init. */
export function provideClosingSurface(surface: ClosingSurface): void {
  setContext(KEY, surface);
}

/** The surface this component is inside, if any. Call during component init. */
export function closingSurface(): ClosingSurface | undefined {
  return getContext<ClosingSurface | undefined>(KEY);
}
