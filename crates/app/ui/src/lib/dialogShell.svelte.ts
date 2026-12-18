// The dialog shell (ADR 0016 rules 2, 19, 20, 21; spec #316 §1.9): a modal
// `<dialog>` that closes itself. It always prevents the native `cancel`, so
// Esc goes through `dismiss` like Cancel does, and both do nothing while its
// command runs. It puts focus back on its opener itself rather than relying
// on `<dialog>`'s built-in restore, which a mouse click on WebKit (where
// buttons don't take focus) or an unmounted dialog would lose.
//
// It reads only a few properties, so it can be tested with plain objects.

import { DialogCommand } from "./dialogCommand.svelte";
import { canvas, fallbackTarget, type Focusable } from "./focusFallback";

/** The `<dialog>` element's part the shell drives. */
export interface ModalElement {
  showModal(): void;
  close(): void;
}

export interface DialogShellOptions {
  /** The control that opened the dialog, where focus goes back. */
  opener: Focusable | null;
  /** Called once the dialog has closed: the owner unmounts it. */
  onClose: () => void;
  /** Where focus goes if the opener has gone: the canvas by default. */
  fallback?: () => Focusable | null;
}

export class DialogShell {
  readonly #command: DialogCommand;
  readonly #options: DialogShellOptions;
  #dialog: ModalElement | null = null;
  #closed = false;

  constructor(options: DialogShellOptions) {
    this.#options = options;
    this.#command = new DialogCommand(() => this.#close());
  }

  /** Whether its command is running. */
  get busy(): boolean {
    return this.#command.busy;
  }

  /** Why its last command failed, if it did. */
  get failure(): string | null {
    return this.#command.failure;
  }

  /** Shows `dialog` as a modal. */
  open(dialog: ModalElement): void {
    this.#dialog = dialog;
    dialog.showModal();
  }

  /** Runs the dialog's verb; it closes on success, keeps the error on failure. */
  run(command: () => Promise<unknown>): Promise<void> {
    return this.#command.run(command);
  }

  /** Cancel: closes the dialog unless its command is running. */
  dismiss = (): void => {
    if (!this.busy) this.#close();
  };

  /** The dialog's `cancel` handler (Esc): never lets the browser close it. */
  cancel = (event: Event): void => {
    event.preventDefault();
    this.dismiss();
  };

  /** The dialog's `keydown` handler: holds Esc back while the command runs. */
  keydown = (event: KeyboardEvent): void => {
    this.#command.keydown(event);
  };

  #close(): void {
    if (this.#closed) return;
    this.#closed = true;
    // Close first: nothing outside an open modal can take focus.
    this.#dialog?.close();
    const { opener, fallback = canvas } = this.#options;
    const openerContainer = opener?.isConnected ? null : fallback();
    fallbackTarget({ opener, openerContainer })?.focus();
    this.#options.onClose();
  }
}
