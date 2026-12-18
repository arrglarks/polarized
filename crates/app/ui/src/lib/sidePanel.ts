// The side panels' rules for closing and swapping (ADR 0016 rules 5, 6,
// 16, 17; spec #316 §11.2, §11.3): a field being edited commits before a
// panel closes or swaps, and nothing typed is dropped.

import { ClosingHooks, provideClosingSurface } from "./closingSurface";
import { markHandled } from "./shortcuts";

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

/** A side panel, as its map view holds it. */
export interface Committable {
  /** Commits a field being edited in it; whether nothing uncommitted is left. */
  commit(): Promise<boolean>;
}

/**
 * Makes the panel being initialised a closing surface: every editable
 * field drawn in it registers itself. Returns the panel's commit, run
 * before it closes or swaps (rule 5): whether nothing uncommitted is left.
 * A failed commit keeps its field open, and the panel then stays. Call
 * during the panel's component init.
 */
export function panelSurface(): () => Promise<boolean> {
  const fields = new ClosingHooks();
  provideClosingSurface({ onClosing: fields.add });
  return async () => fields.run();
}

/** A panel's keydown: Esc that no inner layer handled closes it, as its ×
 * does (rule 17). */
export function closesOnEsc(onClose: () => void) {
  return (event: PanelKey & { preventDefault(): void }): void => {
    if (!closesPanel(event)) return;
    markHandled(event);
    onClose();
  };
}

/** A panel's runner for its edits: a refused one is reported through
 * `onError`. Says whether it worked, so a form can stay open with its
 * draft when it didn't (#294). */
export function reportingRun(onError: (e: unknown) => void) {
  return async (edit: () => Promise<unknown>): Promise<boolean> => {
    try {
      await edit();
      return true;
    } catch (e) {
      onError(e);
      return false;
    }
  };
}
