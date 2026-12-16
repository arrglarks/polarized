/**
 * The line under a claimed signature's row saying where its wormhole leads.
 * Rust works out the far end (ADR 0008); this only words it.
 */
import type { FarEnd } from "./bindings";

/**
 * `N062 → ⌂ J123555 C2 Farm · L · collapsed · XYZ-987`, leaving out the
 * unknown.
 */
export function farEndText(far: FarEnd): string {
  const s = far.system;
  const system = [s.home ? "⌂" : null, s.name, s.class, s.label]
    .filter((p) => p !== null)
    .join(" ");
  const head = [far.hole_type, "→", system].filter((p) => p !== null).join(" ");
  return [head, far.size, far.collapsed ? "collapsed" : null, far.far_sig_id]
    .filter((p) => p !== null)
    .join(" · ");
}
