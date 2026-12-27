/**
 * The words and marks of a conflicting claim (spec #100 §9): one wormhole
 * signature claimed for more than one connection. Rust works out the
 * claimants (ADR 0008); this only says it.
 */
import { ActionArgument } from "./actionArgument.svelte";
import type { Claimant, ConnectionLine } from "./bindings";

/** "Neither (unknown)" in the fix's "Which hole": keep none of the claims. */
export const NEITHER = "";

/**
 * The conflict fix's argument (spec #316 §16.6): which hole to keep, as a
 * claimant's connection ID or {@link NEITHER}, `null` until one is chosen.
 * Its action is Keep, sent with the connection, or `null` for Neither. The
 * choice is cleared when the claimants change (rule 4), so a stale
 * connection is never sent.
 */
export function keepArgument(
  claimants: () => readonly Claimant[],
  keep: (connection: string | null) => Promise<unknown>,
): ActionArgument<string | null> {
  return new ActionArgument<string | null>({
    empty: null,
    options: () => claimants().map((c) => c.connection_id),
    action: (choice) => keep(choice === NEITHER ? null : choice),
  });
}

/** A claimant's far system: its name, then its label if it has one. */
export function claimantName(c: Claimant): string {
  return [c.system.name, c.system.label].filter((p) => p !== null).join(" ");
}

/** "J1 or J2?", or "J1, J2 or J3?" with more: where a conflicting claim's
 * row says it leads. */
export function claimantsText(claimants: Claimant[]): string {
  const names = claimants.map(claimantName);
  const last = names.pop();
  const head = names.join(", ");
  return `${head ? `${head} or ` : ""}${last ?? ""}?`;
}

/** "Conflict: leads to J1 or J2?" */
export function conflictText(claimants: Claimant[]): string {
  return `Conflict: leads to ${claimantsText(claimants)}`;
}

/** What an end of a connection says of its conflicting claim, beside the
 * link to the fix. */
export function claimedTooText(sigId: string): string {
  return `${sigId} is claimed by another connection too.`;
}

/** Whether a connection's line carries the conflict warning. */
export function isConflicted(line: ConnectionLine): boolean {
  return line.a_wormhole.conflict || line.b_wormhole.conflict;
}
