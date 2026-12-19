// Arrow keys in a menu whose items take focus (#350, an exception to ADR
// 0016 rule 18): they move focus among the items and pick nothing.

import type { KeyPress } from "./keys";

/** The index of the item `event` moves focus to from item `from` of
 * `count`, wrapping at the ends, or `null` if it moves nothing. */
export function menuMove(event: KeyPress, from: number, count: number): number | null {
  if (event.altKey || event.ctrlKey || event.metaKey || event.shiftKey) return null;
  switch (event.key) {
    case "ArrowDown":
      return (from + 1) % count;
    case "ArrowUp":
      return (from - 1 + count) % count;
    case "Home":
      return 0;
    case "End":
      return count - 1;
    default:
      return null;
  }
}
