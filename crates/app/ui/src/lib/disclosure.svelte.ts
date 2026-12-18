// The disclosure menu (ADR 0016 rule 18, spec #316 §1.10): a toggle with
// `aria-expanded` and a popover under it. It opens on click, keeps focus on
// the toggle and lets Tab go in without trapping focus. Esc inside closes it
// and puts focus back on the toggle; a click outside closes it without
// moving focus. Opening one menu closes any other. Closing it first commits
// a field being edited in it and cancels a follow-up question open in it:
// they register through `onClosing` (see `closingSurface.ts`). The menu
// closes once that commit lands; if it fails, the menu stays open with the
// field's error, so a draft is never dropped (rule 5).
//
// It reads only a few properties, so it can be tested with plain objects.

import { ClosingHooks, type ClosingHook, type ClosingSurface } from "./closingSurface";
import type { Focusable } from "./focusFallback";
import { menus, type OnlyOne } from "./onlyOne";
import { markHandled } from "./shortcuts";

/** The keydown properties the menu reads. */
export interface MenuKey {
  key: string;
  defaultPrevented: boolean;
  preventDefault(): void;
}

/** Marks every menu's toggle (DisclosureMenu sets it). */
export const MENU_TOGGLE = "[data-menu-toggle]";

/** The one Element method `pointerdown` reads off its target. */
interface Closest {
  closest(selector: string): unknown;
}

export class Disclosure implements ClosingSurface {
  open = $state(false);

  readonly #others: OnlyOne;
  readonly #closing = new ClosingHooks();
  /** A close waiting for a field's commit to land, if one is. */
  #pending: Promise<boolean> | null = null;

  constructor(others: OnlyOne = menus) {
    this.#others = others;
  }

  /** A click on the toggle. Another menu open closes first; if it can't
   * (its field's commit failed), this one stays shut. */
  toggle = (): void => {
    if (this.open) this.close();
    else this.#others.opening(this.close, () => (this.open = true));
  };

  /**
   * Closes the menu, after running what is open in it. Says whether it
   * closed: `false`, or a promise of it, when a field's commit failed and
   * the menu stays open with its error.
   */
  close = (): boolean | Promise<boolean> => {
    if (!this.open) return true;
    if (this.#pending) return this.#pending;
    const closing = this.#closing.run();
    if (closing === true) {
      this.#shut();
      return true;
    }
    this.#pending = closing.then((landed) => {
      this.#pending = null;
      if (landed) this.#shut();
      return !this.open;
    });
    return this.#pending;
  };

  #shut(): void {
    if (!this.open) return;
    this.open = false;
    this.#others.closed(this.close);
  }

  /**
   * Runs `hook` whenever the menu closes, before its contents go: a field
   * commits, a question cancels. A hook that returns a promise holds the
   * menu open until it settles, and `false` keeps it open: a failed commit
   * shows its error in the menu. Returns what unregisters it.
   */
  onClosing(hook: ClosingHook): () => void {
    return this.#closing.add(hook);
  }

  /** A question cancels as the menu closes, like a hook of `onClosing`. */
  onClose(hook: () => void): () => void {
    return this.#closing.add(hook);
  }

  /** A keydown anywhere in the menu, toggle included (rule 16). */
  keydown = (event: MenuKey, toggle: Focusable | null | undefined): void => {
    if (event.key !== "Escape" || event.defaultPrevented || !this.open) return;
    markHandled(event);
    this.close();
    toggle?.focus();
  };

  /** A pointerdown anywhere in the window: outside the menu closes it.
   * One on another menu's toggle is left to that toggle's click, which
   * opens its menu and so closes this one: closing on the press could move
   * that toggle (Leads to on the next row) from under the pointer before
   * the click lands. While `held` (a cascade removal question asks in it,
   * whose preview is on the map) it stays open. */
  pointerdown = (
    target: unknown,
    root: { contains(node: unknown): boolean },
    held = false,
  ): void => {
    if (!this.open || held || root.contains(target)) return;
    if ((target as Partial<Closest> | null)?.closest?.(MENU_TOGGLE)) return;
    this.close();
  };
}
