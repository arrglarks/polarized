// The disclosure menu (ADR 0016 rule 18, spec #316 §1.10): a toggle with
// `aria-expanded` and a popover under it. It opens on click, keeps focus on
// the toggle and lets Tab go in without trapping focus. Esc inside closes it
// and puts focus back on the toggle; a click outside closes it without
// moving focus. Opening one menu closes any other. Closing it first commits
// a field being edited in it and cancels a follow-up question open in it:
// they register through `onClosing` (see `closingSurface.ts`).
//
// It reads only a few properties, so it can be tested with plain objects.

import type { Focusable } from "./focusFallback";
import { menus, type OnlyOne } from "./onlyOne";
import { markHandled } from "./shortcuts";

/** The keydown properties the menu reads. */
export interface MenuKey {
  key: string;
  defaultPrevented: boolean;
  preventDefault(): void;
}

export class Disclosure {
  open = $state(false);

  readonly #others: OnlyOne;
  readonly #closing = new Set<() => void>();

  constructor(others: OnlyOne = menus) {
    this.#others = others;
  }

  /** A click on the toggle. */
  toggle = (): void => {
    if (this.open) this.close();
    else {
      this.open = true;
      this.#others.opened(this.close);
    }
  };

  /** Closes the menu, after running what is open in it. */
  close = (): void => {
    if (!this.open) return;
    for (const hook of [...this.#closing]) hook();
    this.open = false;
    this.#others.closed(this.close);
  };

  /**
   * Runs `hook` whenever the menu closes, before its contents go: a field
   * commits, a question cancels. Returns what unregisters it.
   */
  onClosing(hook: () => void): () => void {
    this.#closing.add(hook);
    return () => this.#closing.delete(hook);
  }

  /** A keydown anywhere in the menu, toggle included (rule 16). */
  keydown = (event: MenuKey, toggle: Focusable | null | undefined): void => {
    if (event.key !== "Escape" || event.defaultPrevented || !this.open) return;
    markHandled(event);
    this.close();
    toggle?.focus();
  };

  /** A pointerdown anywhere in the window: outside the menu closes it. */
  pointerdown = (target: unknown, root: { contains(node: unknown): boolean }): void => {
    if (this.open && !root.contains(target)) this.close();
  };
}
