/**
 * How a character's check against a gated map's access policy is shown,
 * the same everywhere: the Characters menu, a gated invite's preview and
 * the Network menu. Rust decides the verdict (ADR 0008); this only words it.
 */
import type { CheckVerdict } from "./bindings";

const VERDICTS: Record<CheckVerdict, { mark: string; text: string }> = {
  Passes: { mark: "✓", text: "in an allowed corp or alliance" },
  NotAllowed: { mark: "✗", text: "not in an allowed corp or alliance" },
  Unverifiable: {
    mark: "?",
    text: "can't be checked: the EVE servers gave no answer for it",
  },
};

/** The verdict's mark, such as "✓". */
export function verdictMark(verdict: CheckVerdict): string {
  return VERDICTS[verdict].mark;
}

/** The verdict as a phrase, such as "not in an allowed corp or alliance". */
export function verdictText(verdict: CheckVerdict): string {
  return VERDICTS[verdict].text;
}

/** The verdict as a tooltip: its phrase, capitalised. */
export function verdictTitle(verdict: CheckVerdict): string {
  const text = verdictText(verdict);
  return text.charAt(0).toUpperCase() + text.slice(1);
}

/** A corp's, alliance's or character's name, or its raw ID when ESI couldn't say. */
export function nameOrId(e: { id: number; name: string | null }): string {
  return e.name ?? `#${e.id}`;
}
