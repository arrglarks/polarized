// The Signatures section's part in its System panel's close and swap
// (ADR 0016 rules 3, 5, 6; spec #316 §16.1, §16.2): each row's name commits
// like any field, and the Add box, whose fields never commit one at a time,
// keeps what was typed in it.

import { commitAll, type Committable } from "./sidePanel";

/** Whether the Add box holds something typed that closing would drop. */
export function holdsDraft(added: { sigId: string; name: string }): boolean {
  return added.sigId.trim() !== "" || added.name.trim() !== "";
}

/**
 * Commits each row's name, as the panel does before it closes or swaps.
 * `showDraft` is given while the Add box holds a draft: it is called, and
 * the section isn't settled, so the panel stays with the box to finish or
 * cancel. Whether nothing uncommitted is left.
 */
export async function commitSection(
  names: readonly (Committable | null | undefined)[],
  showDraft: (() => void) | null,
): Promise<boolean> {
  const committed = await commitAll(names);
  if (showDraft === null) return committed;
  showDraft();
  return false;
}
