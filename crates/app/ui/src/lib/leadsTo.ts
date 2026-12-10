/**
 * Words for "Leads to" (spec #100 §5.2): when several connections to the
 * named system have their end open, the member picks one of them or a new
 * hole. Rust finds them (ADR 0008); this only words each one.
 */
import { agoText } from "./ago";
import type { OpenConnection } from "./bindings";

/** `N062 · far side XYZ-987 · first seen 3 h ago`, leaving out the unknown. */
export function openConnectionText(hole: OpenConnection, now: number): string {
  return [
    hole.hole_type,
    hole.far_sig_id === null ? null : `far side ${hole.far_sig_id}`,
    `first seen ${agoText(hole.first_seen, now)}`,
  ]
    .filter((p) => p !== null)
    .join(" · ");
}
