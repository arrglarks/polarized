/**
 * How a gated map's owner, managers and ACL are worded in the Network menu
 * (ADR 0018). Rust decides who holds which role, what the ACL holds and
 * whether an edit is allowed (ADR 0008); this only words it.
 */
import type { AclCharacter, CharacterCheck, PeersAcl, RoleHolder } from "./bindings";
import { verdictText } from "./verdict";

/** The owner or a manager, by that member's characters on the roster. */
export function holderText(holder: RoleHolder): string {
  if (holder.characters.length === 0) {
    return holder.you ? "you" : "a member with no character on the roster yet";
  }
  const names = holder.characters.join(", ");
  return holder.you ? `${names} (you)` : names;
}

/** Every manager, or "none". */
export function managersText(managers: RoleHolder[]): string {
  return managers.length === 0 ? "none" : managers.map(holderText).join("; ");
}

/** Whether the ACL is on, and what that means for who gets in. */
export function aclStateText(acl: PeersAcl): string {
  return acl.on
    ? "On: only the characters below get in, if in the access policy"
    : "Off: everyone in the access policy gets in";
}

/** How full the ACL is, as "3 of 1,000 characters". */
export function aclCountText(acl: PeersAcl): string {
  return `${acl.characters.length} of ${acl.max.toLocaleString("en-US")} characters`;
}

/** A character on the ACL, by name or by ID until its name is known. */
export function characterText(c: AclCharacter): string {
  return c.name ?? `#${c.character_id}`;
}

/**
 * The warning shown before adding a character that isn't in the access
 * policy: the ACL narrows the policy and never widens it, so adding it is
 * allowed but won't let it in. `null` for one that passes.
 */
export function addWarning(check: CharacterCheck): string | null {
  switch (check.verdict) {
    case "Passes":
      return null;
    case "NotAllowed":
      return `${check.name} is ${verdictText(check.verdict)}, so the ACL alone won't let them in.`;
    case "Unverifiable":
      return `${check.name} ${verdictText(check.verdict)}.`;
  }
}
