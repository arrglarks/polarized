/**
 * Words for the Map menu's "Remove expired connections automatically" (#720).
 * Rust decides what is due and counts it.
 */
import type { RemoveExpiredOutcome } from "./bindings";
import { plural } from "./plural";

/** What switching it on asks first, if anything would go at once. */
export function removeExpiredQuestion(
  outcome: RemoveExpiredOutcome,
): { message: string; detail: string | undefined } | null {
  if (outcome.kind !== "NeedsConfirmation") return null;
  const { connections, systems } = outcome;
  return {
    message: `Remove ${plural(connections, "expired connection")} for everyone?`,
    detail: systems > 0 ? `${plural(systems, "system")} will be hidden.` : undefined,
  };
}
