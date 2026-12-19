import { markHandled } from "./shortcuts";
import { SearchAnswers } from "./systemSearch";

/** The key event properties the matches read. */
export interface MatchKey {
  key: string;
  preventDefault(): void;
}

/**
 * The matches an editable field suggests as you type (#311): APG's "list
 * autocomplete without automatic selection" on top of the field's own
 * commit rules (ADR 0016 rules 1, 8, 16 and 19). `EditableField.svelte`
 * draws them under the field.
 *
 * No match is active until Down or Up. Enter or Tab with an active match
 * takes it, through `take`, which commits it once; without one they are
 * left to the field, which commits the typed text. Esc closes an open
 * list and is marked handled; otherwise it passes to the field. A match
 * is only ever taken from the answer to the text in the field
 * ({@link SearchAnswers}).
 */
export class FieldMatches<M extends { value: string }> {
  /** The matches on show. */
  found = $state.raw<M[]>([]);
  /** The index of the active match, if Down or Up made one active. */
  active = $state<number | null>(null);
  /** Whether the list is open; it shows only with matches in it. */
  open = $state(false);

  #answers: SearchAnswers<M>;
  #take: (value: string) => Promise<unknown>;
  /** The text in the field now, which can change without typing (Esc
   * reverts it, a chip replaces it). */
  #text: () => string;
  /** The text the matches were asked for. */
  #asked: string | null = null;

  constructor(
    find: (text: string) => Promise<M[]>,
    take: (value: string) => Promise<unknown>,
    text: () => string = () => this.#asked ?? "",
  ) {
    this.#take = take;
    this.#text = text;
    this.#answers = new SearchAnswers(find, (found) => {
      this.found = found;
      this.active = null;
    });
  }

  /** Whether the list shows. */
  get expanded(): boolean {
    return this.open && this.found.length > 0;
  }

  /** The text in the field changed to `text`: asks for its matches. */
  type(text: string): void {
    this.active = null;
    this.#asked = text;
    if (text.trim() === "") {
      this.close();
      this.#answers.clear();
      return;
    }
    this.open = true;
    this.#answers.ask(text);
  }

  /** Closes the list: focus left the field, or a click landed outside. */
  close(): void {
    this.open = false;
    this.active = null;
  }

  /** Takes `match`: it replaces the text and commits once. */
  pick(match: M): Promise<unknown> {
    this.close();
    this.#asked = null;
    this.#answers.clear();
    return this.#take(match.value);
  }

  /** Handles a key in the field, marking the keys it acts on as handled.
   * A key left unmarked is the field's to handle. */
  keydown(event: MatchKey): void {
    // Matches for text no longer in the field are never brought back.
    if (this.#text() !== this.#asked) {
      this.close();
      return;
    }
    switch (event.key) {
      case "ArrowDown":
      case "ArrowUp": {
        const last = this.found.length - 1;
        if (last < 0) return;
        markHandled(event);
        const down = event.key === "ArrowDown";
        if (!this.open || this.active === null) {
          this.open = true;
          this.active = down ? 0 : last;
          return;
        }
        this.active = down ? Math.min(this.active + 1, last) : Math.max(this.active - 1, 0);
        return;
      }
      case "Enter":
      case "Tab": {
        const active = this.expanded ? this.active : null;
        if (active === null) {
          this.close();
          return;
        }
        const match = this.#answers.committable(active);
        // Tab always lets focus leave; Enter on a match from an older
        // answer waits for the newer one instead of committing the text.
        if (event.key === "Enter") markHandled(event);
        if (match !== undefined) this.pick(match);
        else if (event.key === "Tab") this.close();
        return;
      }
      case "Escape":
        if (this.expanded) {
          markHandled(event);
          this.close();
        }
        return;
    }
  }
}

/**
 * A field's keydown handler with `matches` taking their keys first: a key
 * they mark handled goes no further, and the field handles the rest. So
 * Esc closes the list, then reverts the field, then passes up (rule 16).
 */
export function withMatches<E extends MatchKey & { defaultPrevented: boolean; isComposing: boolean }>(
  matches: { keydown(event: MatchKey): void } | null,
  fieldKeydown: (event: E) => unknown,
): (event: E) => void {
  return (event) => {
    if (matches && !event.isComposing) matches.keydown(event);
    if (!event.defaultPrevented) fieldKeydown(event);
  };
}
