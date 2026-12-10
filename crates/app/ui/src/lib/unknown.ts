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
