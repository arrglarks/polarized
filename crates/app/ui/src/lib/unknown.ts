/**
 * What an unknown system's ghost card shows (spec #100 §3.1). Rust resolves
 * its class, from the hole type, set by hand or inferred (ADR 0008, #171,
 * #258); this only picks the text.
 */
import type { SignatureLine, UnknownSystem } from "./bindings";
import { unknownKey } from "./layout";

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

function plain(text: string): Shown {
  return { text, inferred: false };
}

/**
 * A class or size dropdown on the unknown system panel (#258): its `value`,
 * and the label of its default ("") option. An inferred value is that
 * default option, in italic, so choosing any value overrides it; otherwise
 * the default is "not known", which clears a value set by hand.
 */
export function dropdown(
  value: string | null,
  inferred: boolean,
): { value: string; defaultLabel: string; inferredDefault: boolean } {
  return inferred && value !== null
    ? { value: "", defaultLabel: value, inferredDefault: true }
    : { value: value ?? "", defaultLabel: "not known", inferredDefault: false };
}

/**
 * A row's text for the hole type (or `type ?`), then `→ <class>` if known.
 */
export function ghostType(u: Pick<UnknownSystem, "hole_type" | "class">): string {
  const type = u.hole_type ?? "type ?";
  return u.class === null ? type : `${type} → ${u.class}`;
}

/**
 * What an unclaimed signature's row shows of its unknown system (#175): its
 * ghost card's second line, so it can still be read once the ghost is gone
 * (expired). `null` when neither the hole type nor the class is known, as a
 * bare `type ?` adds nothing to a row that already says "Wormhole".
 */
export function rowHoleType(sig: Pick<SignatureLine, "hole_type" | "class">): string | null {
  return sig.hole_type === null && sig.class === null ? null : ghostType(sig);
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

/** Whether two sorted key lists, as from `expiredKeys`, hold the same keys. */
export function sameKeys(a: readonly string[], b: readonly string[]): boolean {
  return a.length === b.length && a.every((key, i) => key === b[i]);
}
