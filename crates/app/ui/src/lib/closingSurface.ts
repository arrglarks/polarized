// A surface that closes (a disclosure menu, a side panel) tells what is
// open in it first (rule 5): an editable field being edited commits, and in
// a menu a follow-up question cancels. The surface provides itself as
// Svelte context; what is inside registers a hook while it is mounted.

import { getContext, onDestroy, setContext } from "svelte";

/** A field's part in its surface closing: a promise of whether its commit
 * landed holds the surface open until it settles, and `false` keeps it
 * open, with the error shown. */
export type ClosingHook = () => void | Promise<boolean>;

export interface ClosingSurface {
  /** Runs `hook` before the surface closes or swaps; returns what
   * unregisters it. */
  onClosing(hook: ClosingHook): () => void;
  /**
   * Runs `hook` when the surface closes, as a question cancels. A side
   * panel has none: closing or swapping it unmounts what is in it, and a
   * click that keeps it shown must not cancel a question in it (rule 15).
   */
  onClose?(hook: () => void): () => void;
}

/** The hooks registered with a surface, run as it closes. */
export class ClosingHooks {
  readonly #hooks = new Set<ClosingHook>();

  add = (hook: ClosingHook): (() => void) => {
    this.#hooks.add(hook);
    return () => this.#hooks.delete(hook);
  };

  /** Runs every hook. `true` at once when none has a commit to wait for;
   * else a promise of whether every commit landed. */
  run(): true | Promise<boolean> {
    const commits = [...this.#hooks]
      .map((hook) => hook())
      .filter((r): r is Promise<boolean> => r instanceof Promise);
    if (commits.length === 0) return true;
    return Promise.all(commits).then((landed) => landed.every(Boolean));
  }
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

/**
 * Makes the component being initialised a surface inside another, as an
 * opened wormhole row is in its panel: it closes by itself, and what is open
 * in it is told when the outer one closes too. Returns its commit, as
 * `panelSurface` does. Call during component init.
 */
export function innerSurface(): () => Promise<boolean> {
  const inside = new ClosingHooks();
  const outer = closingSurface();
  if (outer) onDestroy(outer.onClosing(() => holding(inside.run())));
  provideClosingSurface({ onClosing: inside.add });
  return async () => inside.run();
}

/** What a hook answers for `run`: nothing when there is nothing to wait for. */
function holding(run: true | Promise<boolean>): Promise<boolean> | undefined {
  return run === true ? undefined : run;
}
