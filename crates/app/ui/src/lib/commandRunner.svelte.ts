import { errorMessage } from "./errors";

/**
 * One command at a time, with whether it is running and why it last failed.
 * The edit components share it; each keeps its own rules for what happens
 * around a run (ADR 0016).
 */
export class CommandRunner {
  /** Why the last command failed, until the next run or until cleared. */
  failure = $state<string | null>(null);
  #busy = $state(false);

  /** Whether a command is running. */
  get busy(): boolean {
    return this.#busy;
  }

  /** Runs `command` unless one is already running. Says whether it ran and
   * succeeded. What must happen before `busy` clears belongs inside
   * `command`; what must wait until after it goes after `run`. */
  async run(command: () => Promise<unknown>): Promise<boolean> {
    if (this.#busy) return false;
    this.#busy = true;
    this.failure = null;
    try {
      await command();
      return true;
    } catch (e) {
      this.failure = errorMessage(e);
      return false;
    } finally {
      this.#busy = false;
    }
  }
}
