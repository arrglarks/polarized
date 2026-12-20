/**
 * The item a side panel is open for (a connection, or an unknown system by
 * `unknownKey`), kept only while that item is in the view (#297). Once it
 * leaves, by removal, a claim or expiry, the panel closes for good: if the
 * item comes back later, by undo or a peer's edit, its panel stays closed
 * until it's opened again.
 */
export function stillOpen(open: string | null, present: readonly string[]): string | null {
  return open !== null && present.includes(open) ? open : null;
}

/** A connection whose founding signature is being switched (#397): another
 * connection, with another ID, takes its place. */
export type Replacement = {
  /** The connection the panel is open for. */
  from: string;
  /** The one that takes its place, once Rust has answered with it. */
  to: string | null;
};

/**
 * `stillOpen`, with the panel following `replacement`. The view's push and
 * Rust's answer come in either order, so until the answer the panel stays
 * open even with its connection gone.
 */
export function openAfterSwitch(
  open: string | null,
  present: readonly string[],
  replacement: Replacement | null,
): string | null {
  if (replacement === null || replacement.from !== open) return stillOpen(open, present);
  if (replacement.to === null) return open;
  return present.includes(replacement.to) ? replacement.to : stillOpen(open, present);
}
