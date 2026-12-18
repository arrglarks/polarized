// Cards act on Enter and Space (ADR 0016 rule 19, spec #316 §2.5): on a
// focused card, either key does what a click does, and Esc closes that
// card's panel. Svelte Flow's own node keys only highlight the card, so
// the map canvas reads the key itself.

import type { KeyPress } from "./keys";

/** What a key on a focused card asks for. */
export interface CardKey {
  /** The card's Svelte Flow node ID. */
  id: string;
  /** `open` does what a click does; `close` closes the card's panel. */
  action: "open" | "close";
}

/** The element properties `cardKey` reads from the key's target. */
interface CardTarget {
  classList?: { contains(name: string): boolean };
  getAttribute?(name: string): string | null;
}

const ACTIONS: Record<string, CardKey["action"]> = {
  Enter: "open",
  " ": "open",
  Escape: "close",
};

/**
 * The card action `event` asks for, if it is Enter, Space or Esc pressed
 * with no modifier on a card itself (Svelte Flow's node wrapper, which
 * takes the focus), and no nearer layer has handled it.
 */
export function cardKey(event: KeyPress & { target: unknown }): CardKey | null {
  if (event.defaultPrevented || event.ctrlKey || event.metaKey || event.altKey) return null;
  const action = ACTIONS[event.key];
  if (!action) return null;
  const target = event.target as CardTarget | null;
  if (!target?.classList?.contains("svelte-flow__node")) return null;
  const id = target.getAttribute?.("data-id");
  return id ? { id, action } : null;
}
