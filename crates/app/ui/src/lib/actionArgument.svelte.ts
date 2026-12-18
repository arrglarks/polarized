// An action with its argument (ADR 0016 rule 4, spec #316 §1.6): a button
// whose action takes a value chosen beside it, as PolicyPicker's Add takes
// the name in its box, or a conflict's Keep takes "Which hole". The argument
// is never written on its own: only pressing the action uses it. It is
// cleared when its options change, so a stale choice is never sent.
//
// It reads only a few properties, so it can be tested with plain objects.

import { errorMessage } from "./errors";
import { markHandled } from "./shortcuts";

export interface ActionArgumentOptions<T> {
  /** The action, run with the argument when pressed: a command. */
  action: (value: T) => Promise<unknown>;
  /** The argument when nothing is chosen, as `""` for a text box. */
  empty: T;
  /**
   * The argument's options, as plain keys (a claimant's connection ID, not
   * the pushed object, which is new on every push). A choice made for other
   * options is dropped. Leave out for a free text argument.
   */
  options?: () => readonly unknown[];
  /** Whether `value` counts as nothing chosen: `value === empty` by default. */
  isEmpty?: (value: T) => boolean;
}

/** The key event properties the argument's control hands over. */
export interface ArgumentKey {
  key: string;
  isComposing?: boolean;
  preventDefault(): void;
}

export class ActionArgument<T> {
  #chosen = $state.raw<{ value: T; options: readonly unknown[] } | null>(null);
  #busy = $state(false);
  #failure = $state<string | null>(null);
  readonly #action: (value: T) => Promise<unknown>;
  readonly #empty: T;
  readonly #options: () => readonly unknown[];
  readonly #isEmpty: (value: T) => boolean;

  constructor({ action, empty, options = () => [], isEmpty }: ActionArgumentOptions<T>) {
    this.#action = action;
    this.#empty = empty;
    this.#options = options;
    this.#isEmpty = isEmpty ?? ((value) => value === empty);
  }

  /** The chosen argument, or `empty` if none was chosen for these options. */
  get value(): T {
    const chosen = this.#chosen;
    return chosen !== null && same(chosen.options, this.#options()) ? chosen.value : this.#empty;
  }

  /** Chooses the argument (for these options); drops the last failure. */
  set value(value: T) {
    this.#chosen = { value, options: [...this.#options()] };
    this.#failure = null;
  }

  /** Whether nothing is chosen. */
  get empty(): boolean {
    return this.#isEmpty(this.value);
  }

  /** Whether the action is running. */
  get busy(): boolean {
    return this.#busy;
  }

  /** Why the action last failed, until the argument changes or it runs again. */
  get failure(): string | null {
    return this.#failure;
  }

  clear(): void {
    this.#chosen = null;
  }

  /**
   * Presses the action: runs it with the argument, unless nothing is chosen
   * or it is already running. Success clears the argument; a failure keeps
   * it, with `failure` saying why.
   */
  async press(): Promise<void> {
    if (this.#busy || this.empty) return;
    const value = this.value;
    this.#busy = true;
    this.#failure = null;
    try {
      await this.#action(value);
      this.clear();
    } catch (e) {
      this.#failure = errorMessage(e);
    } finally {
      this.#busy = false;
    }
  }

  /**
   * A key in the argument's text box (rules 16 and 19): Enter presses the
   * action (and never submits a form around it), Esc clears what was typed,
   * and Esc in an empty box passes up, as to the dialog it sits in.
   */
  keydown(event: ArgumentKey): void {
    if (event.key === "Enter" && !event.isComposing) {
      markHandled(event);
      void this.press();
    } else if (event.key === "Escape" && this.value !== this.#empty) {
      markHandled(event);
      this.clear();
    }
  }
}

function same(a: readonly unknown[], b: readonly unknown[]): boolean {
  return a.length === b.length && a.every((x, i) => x === b[i]);
}
