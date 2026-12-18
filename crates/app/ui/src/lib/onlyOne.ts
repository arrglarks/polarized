// Keeps one of a kind open in the window: one disclosure menu (rule 18),
// one follow-up question (rule 15). Opening one closes the one before.

/** Something that can be closed by another of its kind opening. */
export type Close = () => void;

export class OnlyOne {
  #current: Close | null = null;

  /** `close` has just opened: closes whichever was open before. */
  opened(close: Close): void {
    const previous = this.#current;
    this.#current = close;
    if (previous && previous !== close) previous();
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
