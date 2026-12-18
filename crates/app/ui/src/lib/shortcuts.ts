/**
 * The one filter every window-wide shortcut goes through (ADR 0016, rule 22):
 * paste onto the map now, Cmd/Ctrl+Z for the undo toast later.
 *
 * A layer that handles a key itself (Esc in a field, a menu, a follow-up
 * question: rule 16) calls `markHandled`, so outer layers and this filter
 * skip it. The mark is `preventDefault`, which also stops a `<dialog>` from
 * treating a handled Esc as its own cancel.
 */

/** What the filter reads from the page: whether a modal dialog is open. */
export interface ShortcutPage {
  querySelector(selector: string): unknown;
}

/** Marks `event` as handled by the layer it reached first. */
export function markHandled(event: { preventDefault(): void }): void {
  event.preventDefault();
}

/**
 * Whether a window-wide shortcut fires for `event`. It doesn't when a layer
 * has handled the event, a modal dialog is open, or the target is a field
 * (`input`, `textarea`, `select`, contenteditable) or sits inside `.nokey`.
 */
export function shortcutFires(
  event: { target: EventTarget | null; defaultPrevented: boolean },
  page: ShortcutPage = document,
): boolean {
  if (event.defaultPrevented) return false;
  if (page.querySelector("dialog:modal") !== null) return false;
  const target = event.target as FilterElement | null;
  if (target !== null && isField(target)) return false;
  for (let el = target; el; el = el.parentElement ?? null) {
    if (el.classList?.contains("nokey")) return false;
  }
  return true;
}

/** The element properties the filter reads. */
interface FilterElement {
  tagName?: string;
  isContentEditable?: boolean;
  classList?: { contains(name: string): boolean };
  parentElement?: FilterElement | null;
}

const FIELDS = new Set(["INPUT", "TEXTAREA", "SELECT"]);

/** Whether `element` is a field that keeps its own keys and paste. */
function isField(element: FilterElement): boolean {
  return FIELDS.has(element.tagName ?? "") || element.isContentEditable === true;
}
