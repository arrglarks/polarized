// The side panels' rules for closing and swapping (ADR 0016 rules 5, 6,
// 16, 17; spec #316 §11.2, §11.3): a field being edited commits before a
// panel closes or swaps, and nothing typed is dropped.

/** The key properties `closesPanel` reads. */
export interface PanelKey {
  key: string;
  defaultPrevented: boolean;
  isComposing: boolean;
  altKey: boolean;
  ctrlKey: boolean;
  metaKey: boolean;
  shiftKey: boolean;
}

/**
 * Whether a key pressed inside a side panel closes it, as its × does: Esc
 * that no inner layer (a changed field, a search's list, a question) has
 * handled (rule 16).
 */
export function closesPanel(event: PanelKey): boolean {
  if (event.key !== "Escape" || event.defaultPrevented || event.isComposing) return false;
  return !(event.altKey || event.ctrlKey || event.metaKey || event.shiftKey);
}

/**
 * The system whose panel shows. It is the selected one, except while a
 * field in the shown panel is being edited: a jump moves the selection at
 * once, but the panel waits to swap until the edit commits or is cancelled
 * (rule 6). A panel whose system has left the view holds nothing.
 */
export function shownSystem({
  shown,
  selected,
  editing,
  present,
}: {
  shown: number | null;
  selected: number | null;
  editing: boolean;
  present: readonly number[];
}): number | null {
  const holds = editing && shown !== null && present.includes(shown);
  return holds ? shown : selected;
}

/** A field that commits before its panel closes. */
export interface Committable {
  /** Whether the field holds nothing uncommitted afterwards. */
  commit(): Promise<boolean>;
}

/**
 * Commits every field drawn in a panel (rule 5). Whether all of them hold
 * nothing uncommitted afterwards: a failed commit keeps its field open, and
 * its panel then stays.
 */
export async function commitAll(
  fields: readonly (Committable | null | undefined)[],
): Promise<boolean> {
  const results = await Promise.all(fields.map((f) => f?.commit() ?? true));
  return results.every(Boolean);
}
