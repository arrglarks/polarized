import { errorMessage } from "./errors";
import { isSubmitChord } from "./keys";
import { markHandled } from "./shortcuts";

/**
 * An editable field's state (spec #316 §1.4; ADR 0016 rules 1, 5, 7, 16,
 * 19). `EditableField.svelte` draws it; this holds what it shows and when
 * it commits.
 */
export class FieldEdit {
  /** What the field shows, and what you type into. */
  draft = $state("");
  /** Why the last commit failed, until the next one or Esc. */
  failure = $state<string | null>(null);
  /** Whether a commit is running. */
  busy = $state(false);

  /** The value your edit started from. */
  #base = $state("");
  /** The latest pushed value. */
  #pushed = $state("");

  #write: (value: string) => Promise<unknown>;
  /** The commit running, if one is. */
  #running: Promise<boolean> | null = null;
  #multiline: boolean;

  constructor(
    value: string,
    write: (value: string) => Promise<unknown>,
    { multiline = false }: { multiline?: boolean } = {},
  ) {
    this.#write = write;
    this.#multiline = multiline;
    this.draft = value;
    this.#base = value;
    this.#pushed = value;
  }

  /** Whether the field holds a change not yet committed, or is committing
   * one. Its surface holds a swap while this is true (rule 6). */
  get editing(): boolean {
    return this.busy || this.failure !== null || this.draft !== this.#base;
  }

  /** A peer's value that came while you edit, unless it matches what you
   * started from or what you typed (rule 7). */
  get peerValue(): string | null {
    if (!this.editing) return null;
    const theirs = this.#pushed;
    if (same(theirs, this.#base) || same(theirs, this.draft)) return null;
    return theirs;
  }

  /** Takes the peer's value and ends the edit. Writes nothing. */
  useTheirs(): void {
    this.#reset();
  }

  /** Takes the latest pushed value. A field you aren't editing shows it. */
  pushed(value: string): void {
    this.#pushed = value;
    if (!this.editing) this.#reset();
  }

  /** The field's keydown handler. */
  keydown = async (event: KeyboardEvent): Promise<void> => {
    if (event.isComposing) return;
    if (event.key === "Escape") {
      if (this.draft === this.#base && this.failure === null) return;
      markHandled(event);
      this.#reset();
      return;
    }
    // Enter commits; in a multi-line field Enter adds a line, and
    // Cmd/Ctrl+Enter commits.
    if (this.#multiline ? isSubmitChord(event) : event.key === "Enter") {
      event.preventDefault();
      await this.commit();
    }
  };

  /** Puts `value` in place of what you typed and commits it, once: a
   * possible-type chip clicked over typed text (rule 8). A commit already
   * running finishes first. Otherwise the value is in place at once, so
   * leaving the field right after (Tab on a match, #311) joins this
   * commit instead of writing the typed text. */
  async replace(value: string): Promise<void> {
    if (this.#running) await this.#running;
    this.draft = value;
    await this.commit();
  }

  /** Commits what you typed, unless it is unchanged. A commit while one
   * runs writes nothing more and waits for that one. A failure keeps the
   * text and shows the error. Says whether the field holds nothing
   * uncommitted afterwards, so a closing surface knows it may close
   * (rule 5). */
  commit(): Promise<boolean> {
    this.#running ??= this.#commit().finally(() => (this.#running = null));
    return this.#running;
  }

  async #commit(): Promise<boolean> {
    const value = this.draft;
    if (same(value, this.#base)) {
      this.#base = value;
      this.failure = null;
      return true;
    }
    this.busy = true;
    this.failure = null;
    try {
      await this.#write(value);
      this.#base = value;
    } catch (e) {
      this.failure = errorMessage(e);
    } finally {
      this.busy = false;
    }
    return !this.editing;
  }

  /** Shows the latest pushed value and drops your change and its error. */
  #reset(): void {
    this.draft = this.#pushed;
    this.#base = this.#pushed;
    this.failure = null;
  }
}

/** Whether two values are the same once trimmed, as Rust stores them. */
function same(a: string, b: string): boolean {
  return a.trim() === b.trim();
}
