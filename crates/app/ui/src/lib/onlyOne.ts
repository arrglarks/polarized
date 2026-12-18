// Keeps one of a kind open in the window: one disclosure menu (rule 18),
// one follow-up question (rule 15). Opening one closes the one before.

/**
 * Closes something that another of its kind is opening over. It may
 * refuse, as a menu whose field's commit failed stays open with the error:
 * it then returns `false`, or a promise of `false`.
 */
export type Close = () => unknown;

export class OnlyOne {
  #current: Close | null = null;
  /** Counts openings, so only the newest of those waiting goes ahead. */
  #turn = 0;

  /**
   * `close`'s owner wants to open: closes whichever is open first, then
   * calls `open`. If that one refuses to close, `open` is never called and
   * it stays the open one, so two are never open at once. While it is still
   * closing (a field's commit runs), a newer opening replaces this one.
   */
  opening(close: Close, open: () => void): void {
    const turn = ++this.#turn;
    const previous = this.#current;
    const go = (closed: unknown) => {
      if (closed === false || turn !== this.#turn) return;
      this.#current = close;
      open();
    };
    if (!previous || previous === close) return go(true);
    const closing = previous();
    if (closing instanceof Promise) void closing.then(go);
    else go(closing);
  }

  /** `close`'s owner has closed (or gone): forgets it. */
  closed(close: Close): void {
    if (this.#current === close) this.#current = null;
  }
}

/** The window's menus: opening one closes any other. */
export const menus = new OnlyOne();

/** The window's follow-up questions: only one is open at a time. */
export const questions = new OnlyOne();
