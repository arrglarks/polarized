import { CommandRunner } from "./commandRunner.svelte";

/**
 * The command a dialog submits. A running command can't be cancelled from
 * its dialog (#295): while it runs, `cancel` holds the dialog open on Esc,
 * and the dialog disables its Cancel button on `busy`. On success the
 * dialog closes; on failure it stays open and shows `failure`.
 */
export class DialogCommand {
  #runner = new CommandRunner();
  #onClose: () => void;

  constructor(onClose: () => void) {
    this.#onClose = onClose;
  }

  get busy(): boolean {
    return this.#runner.busy;
  }

  get failure(): string | null {
    return this.#runner.failure;
  }

  /** Runs `command` unless one is already running. */
  async run(command: () => Promise<unknown>): Promise<void> {
    await this.#runner.run(async () => {
      await command();
      this.#onClose();
    });
  }

  /** The dialog's `cancel` handler: Esc does nothing while a command runs. */
  cancel = (event: Event): void => {
    if (this.busy) event.preventDefault();
  };

  /** The dialog's `keydown` handler: holds Esc back while a command runs.
   * `cancel` alone isn't enough in Chromium (WebView2 on Windows), which
   * lets a page cancel it only once per user activation, so a second Esc
   * would close the dialog anyway. */
  keydown = (event: KeyboardEvent): void => {
    if (this.busy && event.key === "Escape") event.preventDefault();
  };
}
