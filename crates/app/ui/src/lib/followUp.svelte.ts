// The follow-up question (ADR 0016 rules 15, 19, 21; spec #316 §1.7): it
// replaces the control that started it until it is answered. Esc cancels
// it; leaving it by Tab or click neither confirms nor cancels it. It closes
// when answered, when its control disappears (`dispose`), or when another
// question opens: only one is open in the window, and the last two count
// as Cancel. While its verb runs, Esc and Cancel do nothing; a failed verb
// keeps it open with why.

import { errorMessage } from "./errors";
import { questions, type OnlyOne } from "./onlyOne";
import { markHandled } from "./shortcuts";
import type { MenuKey } from "./disclosure.svelte";

export class FollowUp {
  asking = $state(false);
  busy = $state(false);
  failure = $state<string | null>(null);
  /** Called whenever it closes unanswered, however that happens. */
  onCancel: (() => void) | null = null;

  readonly #others: OnlyOne;

  constructor(others: OnlyOne = questions) {
    this.#others = others;
  }

  /** The control's click: opens the question in its place. */
  ask = (): void => {
    if (this.asking) return;
    this.#others.opening(this.#closeUnanswered, () => {
      this.failure = null;
      this.asking = true;
    });
  };

  /** Cancel, or Esc: closes it unless its verb is running. */
  cancel = (): void => {
    if (!this.busy) this.#closeUnanswered();
  };

  /** Runs the verb; the question closes once it succeeds. */
  answer = async (verb: () => Promise<unknown>): Promise<void> => {
    if (!this.asking || this.busy) return;
    this.busy = true;
    this.failure = null;
    try {
      await verb();
      this.#close();
    } catch (e) {
      this.failure = errorMessage(e);
    } finally {
      this.busy = false;
    }
  };

  /** A keydown inside the question: Esc cancels it, and no outer layer sees it. */
  keydown = (event: MenuKey): void => {
    if (event.key !== "Escape" || event.defaultPrevented || !this.asking) return;
    markHandled(event);
    this.cancel();
  };

  /** Its control has disappeared: the question goes with it, as a Cancel. */
  dispose = (): void => {
    this.#closeUnanswered();
  };

  #closeUnanswered = (): void => {
    if (!this.asking) return;
    this.#close();
    this.onCancel?.();
  };

  #close(): void {
    this.asking = false;
    this.#others.closed(this.#closeUnanswered);
  }
}
