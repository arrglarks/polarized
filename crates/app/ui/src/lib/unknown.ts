/**
 * What an unknown system's ghost card shows (spec #100 §3.1). Rust resolves
 * the hole type's class (ADR 0008); this only picks the text.
 */
import type { UnknownSystem } from "./bindings";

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
