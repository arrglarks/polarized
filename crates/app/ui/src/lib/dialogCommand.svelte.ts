import { errorMessage } from "./errors";

/**
 * The command a dialog submits. A running command can't be cancelled from
 * its dialog (#295): while it runs, `cancel` holds the dialog open on Esc,
 * and the dialog disables its Cancel button on `busy`. On success the
 * dialog closes; on failure it stays open and shows `failure`.
 */
export class DialogCommand {
  busy = $state(false);
  failure = $state<string | null>(null);

  #onClose: () => void;

  constructor(onClose: () => void) {
    this.#onClose = onClose;
  }

  /** Runs `command` unless one is already running. */
  async run(command: () => Promise<unknown>): Promise<void> {
    if (this.busy) return;
    this.busy = true;
    this.failure = null;
    try {
      await command();
      this.#onClose();
    } catch (e) {
      this.failure = errorMessage(e);
    } finally {
      this.busy = false;
    }
  }

  /** The dialog's `cancel` handler: Esc does nothing while a command runs. */
  cancel = (event: Event): void => {
    if (this.busy) event.preventDefault();
  };
}
