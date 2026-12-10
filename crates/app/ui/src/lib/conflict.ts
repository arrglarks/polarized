/**
 * The words and marks of a conflicting claim (spec #100 §9): one wormhole
 * signature claimed for more than one connection. Rust works out the
 * claimants (ADR 0008); this only says it.
 */
import type { Claimant, ConnectionLine } from "./bindings";

/** A claimant's far system: its name, then its label if it has one. */
export function claimantName(c: Claimant): string {
  return [c.system.name, c.system.label].filter((p) => p !== null).join(" ");
}

/** "Conflict: leads to J1 or J2?", or "J1, J2 or J3" with more. */
export function conflictText(claimants: Claimant[]): string {
  const names = claimants.map(claimantName);
  const last = names.pop();
  const head = names.join(", ");
  return `Conflict: leads to ${head ? `${head} or ` : ""}${last ?? ""}?`;
}

/** Whether a connection's line carries the conflict warning. */
export function isConflicted(line: ConnectionLine): boolean {
  return line.a_wormhole.conflict || line.b_wormhole.conflict;
}
