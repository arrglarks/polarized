// The System panel's Connections section (spec #316 §15.5, ADR 0016 rules
// 33 and 34): one row per connection at the selected system, so a keyboard
// user reaches each one, as connection lines stay out of Tab order.
import type { ConnectionLine } from "./bindings";
import { isConflicted } from "./conflict";
import { lineLabel } from "./wormhole";

export interface ConnectionRow {
  /** The connection's ID, to open its panel. */
  id: string;
  /** The far system's ID and name. */
  far: number;
  name: string;
  /** Which of several connections to the same far system this is: this
   * end's sig ID, or "jumped" without one. `null` when it is the only one. */
  which: string | null;
  /** The line's own label text, as on the map; `null` when it has none. */
  label: ReturnType<typeof lineLabel>;
  collapsed: boolean;
  /** Drawn as an EVE-Scout import. */
  imported: boolean;
}

/**
 * The rows for every connection at `system` in `lines` at `now`, folded
 * away or not: sorted by far system name, then by this end's sig ID.
 */
export function connectionRows(
  system: number,
  lines: ConnectionLine[],
  nameOf: (systemId: number) => string,
  now: number,
): ConnectionRow[] {
  const here = lines.filter((l) => l.a === system || l.b === system);
  const farOf = (l: ConnectionLine) => (l.a === system ? l.b : l.a);
  const perFar = new Map<number, number>();
  for (const l of here) perFar.set(farOf(l), (perFar.get(farOf(l)) ?? 0) + 1);
  return here
    .map((l) => {
      const far = farOf(l);
      const sig = (l.a === system ? l.a_wormhole : l.b_wormhole).sig_id;
      const row: ConnectionRow = {
        id: l.id,
        far,
        name: nameOf(far),
        which: perFar.get(far)! > 1 ? (sig ?? "jumped") : null,
        label: lineLabel(l, now, { conflict: isConflicted(l) }),
        collapsed: l.collapsed,
        imported: l.eve_scout_entry !== null,
      };
      return { row, sig: sig ?? "" };
    })
    .sort((x, y) => compare(x.row.name, y.row.name) || compare(x.sig, y.sig))
    .map(({ row }) => row);
}

function compare(x: string, y: string): number {
  return x < y ? -1 : x > y ? 1 : 0;
}
