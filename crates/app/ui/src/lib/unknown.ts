/**
 * What an unknown system's ghost card shows (spec #100 §3.1). Rust resolves
 * its class, from the hole type or set by hand (ADR 0008, #171); this only
 * picks the text.
 */
import type { SignatureLine, UnknownSystem } from "./bindings";
import { unknownKey } from "./layout";

/** The badge: the class it leads into, or `?` if not known. */
export function ghostBadge(u: UnknownSystem): string {
  return u.leads_to ?? "?";
}

/** The second line: the hole type (or `type ?`), then `→ <class>` if known. */
export function ghostType(u: UnknownSystem): string {
  return holeTypeText(u.hole_type, u.leads_to);
}

/**
 * What an unclaimed signature's row shows of its unknown system (#175): its
 * ghost card's second line, so it can still be read once the ghost is gone
 * (expired). `null` when neither the hole type nor the class is known, as a
 * bare `type ?` adds nothing to a row that already says "Wormhole".
 */
export function rowHoleType(sig: Pick<SignatureLine, "hole_type" | "class">): string | null {
  return sig.hole_type === null && sig.class === null
    ? null
    : holeTypeText(sig.hole_type, sig.class);
}

function holeTypeText(holeType: string | null, cls: string | null): string {
  const type = holeType ?? "type ?";
  return cls === null ? type : `${type} → ${cls}`;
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
