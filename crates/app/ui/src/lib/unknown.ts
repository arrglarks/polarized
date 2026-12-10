/**
 * What an unknown system's ghost card shows (spec #100 §3.1). Rust resolves
 * the hole type's class (ADR 0008); this only picks the text.
 */
import type { UnknownSystem } from "./bindings";
import { unknownKey } from "./layout";

/** The badge: the class the hole type leads to, or `?` (none, or a K162). */
export function ghostBadge(u: UnknownSystem): string {
  return u.leads_to ?? "?";
}

/** The second line: the hole type (or `type ?`), then `→ <class>` if known. */
export function ghostType(u: UnknownSystem): string {
  if (u.hole_type === null) return "type ?";
  return u.leads_to === null ? u.hole_type : `${u.hole_type} → ${u.leads_to}`;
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
