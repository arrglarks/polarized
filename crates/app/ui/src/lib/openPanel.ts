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
