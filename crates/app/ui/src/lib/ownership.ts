// A gated map's managers and ownership as the Network and Map menus show
// them (ADR 0018, #406). Rust decides what the owner may do; this only words
// it.
import type { LeaveOutcome, RoleMember } from "./bindings";

/** A member, by its characters on the roster, or else its address. */
export function roleMemberText(member: RoleMember): string {
  if (member.characters.length > 0) return member.characters.join(", ");
  return member.short_address ?? "A member not on the roster yet";
}

/** Said while the ownership chain is forked. */
export const FROZEN_TEXT =
  "This map's ownership forked, so owner actions are frozen until the group moves to a new map. " +
  "The ACL stays editable.";

/** What Leave map asks next, if Rust wants the owner to confirm. */
export function leaveAnywayQuestion(
  outcome: LeaveOutcome,
): { message: string; detail: string } | null {
  if (outcome.kind !== "NeedsOwnerConfirmation") return null;
  return {
    message: `Leave ${outcome.map} anyway?`,
    detail:
      "You own it and haven't handed ownership over. Leave anyway: nobody will be able to change the managers.",
  };
}
