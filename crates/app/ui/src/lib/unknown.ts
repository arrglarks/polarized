/**
 * What an unknown system's ghost card shows (spec #100 §3.1). Rust resolves
 * its class, from the hole type or set by hand (ADR 0008, #171); this only
 * picks the text.
 */
import type { UnknownSystem } from "./bindings";
import { unknownKey } from "./layout";

/**
 * The classes a member can set by hand on the unknown-system panel (#171),
 * in the order offered, by the short names Rust takes and sends.
 */
export const CLASSES = [
  "HS",
  "LS",
  "NS",
  "Pochven",
  "Thera",
  "C1",
  "C2",
  "C3",
  "C4",
  "C5",
  "C6",
  "C13",
  "C14",
  "C15",
  "C16",
  "C17",
  "C18",
] as const;

/** The badge: the class it leads into, or `?` if not known. */
export function ghostBadge(u: UnknownSystem): string {
  return u.leads_to ?? "?";
}

/** The second line: the hole type (or `type ?`), then `→ <class>` if known. */
export function ghostType(u: UnknownSystem): string {
  const type = u.hole_type ?? "type ?";
  return u.leads_to === null ? type : `${type} → ${u.leads_to}`;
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
