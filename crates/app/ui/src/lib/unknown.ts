/**
 * What an unknown system's ghost card shows (spec #100 §3.1). Rust resolves
 * its class, from the hole type, set by hand or inferred (ADR 0008, #171,
 * #258); this only picks the text.
 */
import type { SignatureLine, UnknownSystem } from "./bindings";
import { classColour, inferredClassColour } from "./classColour";
import { unknownKey } from "./picture";

/**
 * A value the map shows, and whether it is inferred (#258): an inferred
 * one is shown in the inferred style, italic with a dotted underline, and
 * never with the word "inferred".
 */
export type Shown = { text: string; inferred: boolean };

/** The badge: the class it leads into, or `?` if not known. */
export function ghostBadge(u: UnknownSystem): Shown {
  return u.class === null ? plain("?") : { text: u.class, inferred: u.class_inferred };
}

/**
 * The ghost card's second line: the hole type, entered or inferred (or
 * `type ?`), then `→ <class>` if known.
 */
export function ghostLine(u: UnknownSystem): { type: Shown; class: Shown | null } {
  const type =
    u.hole_type !== null
      ? plain(u.hole_type)
      : u.inferred_hole_type !== null
        ? { text: u.inferred_hole_type, inferred: true }
        : plain("type ?");
  return {
    type,
    class: u.class === null ? null : { text: u.class, inferred: u.class_inferred },
  };
}

/**
 * The ghost card's `--class-colour` (#424): its class's colour, as on a
 * system card, toned down when the class is inferred. `null` without a
 * class, so the card stays muted.
 */
export function ghostColour(u: UnknownSystem): string | null {
  if (u.class === null) return null;
  return u.class_inferred ? inferredClassColour(u.class) : classColour(u.class);
}

function plain(text: string): Shown {
  return { text, inferred: false };
}

/**
 * Whether a signature (an unknown system, or a row in a signature list) is
 * expired at `now`: Rust works out when (spec #100 §2) and sends it as
 * `expires_at`, `null` for one that can't expire; the UI only compares it
 * with its clock, so time passing never needs a push.
 */
export function isExpired(sig: { expires_at: number | null }, now: number): boolean {
  return sig.expires_at !== null && now >= sig.expires_at;
}

/** The keys (`unknownKey`) of the unknown systems expired at `now`, sorted. */
export function expiredKeys(unknowns: UnknownSystem[], now: number): string[] {
  return unknowns
    .filter((u) => isExpired(u, now))
    .map(unknownKey)
    .sort();
}

/** `view` as it is drawn at `now`: an expired unknown system has no card and
 * takes no room in a layout either. */
export function withoutExpired<T extends { unknowns: UnknownSystem[] }>(view: T, now: number): T {
  return { ...view, unknowns: view.unknowns.filter((u) => !isExpired(u, now)) };
}

/** Whether two sorted key lists, as from `expiredKeys`, hold the same keys. */
export function sameKeys(a: readonly string[], b: readonly string[]): boolean {
  return a.length === b.length && a.every((key, i) => key === b[i]);
}
