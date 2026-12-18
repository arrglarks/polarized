// The Signatures section's part in its System panel's close and swap
// (ADR 0016 rules 3, 5, 6; spec #316 §16.1, §16.2): each row's name commits
// like any field, and the Add box, whose fields never commit one at a time,
// keeps what was typed in it.

import type { ClosingHook } from "./closingSurface";

/** Whether the Add box holds something typed that closing would drop. */
export function holdsDraft(added: { sigId: string; name: string }): boolean {
  return added.sigId.trim() !== "" || added.name.trim() !== "";
}

/**
 * The Add box's hook on its panel's close: while it `holds` a draft, it is
 * shown (`show`) and the panel stays, to finish or cancel it.
 */
export function keepDraft(holds: () => boolean, show: () => void): ClosingHook {
  return () => {
    if (!holds()) return;
    show();
    return Promise.resolve(false);
  };
}
