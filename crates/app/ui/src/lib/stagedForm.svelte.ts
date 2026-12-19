import { CommandRunner } from "./commandRunner.svelte";
import { markHandled } from "./shortcuts";

/** A field as the staged form reads it from a key press's target. */
interface FormField {
  tagName?: string;
  type?: string;
  value?: string;
  dispatchEvent?(event: Event): boolean;
}

/** Input types that aren't a single line of text: Enter there isn't the verb. */
const NOT_TEXT = new Set(["button", "checkbox", "radio", "submit", "reset", "file", "color"]);

/**
 * A staged form box's state (spec #316 §1.5; ADR 0016 rules 3, 19).
 * `StagedFormBox.svelte` draws it. It applies nothing until its verb is
 * pressed, and its fields never commit one at a time.
 */
export class StagedForm {
  #runner = new CommandRunner();
  #apply: () => Promise<unknown>;
  #done: () => void;
  #cancel: () => void;

  constructor(
    apply: () => Promise<unknown>,
    { done, cancel }: { done: () => void; cancel: () => void },
  ) {
    this.#apply = apply;
    this.#done = done;
    this.#cancel = cancel;
  }

  /** Why the verb was refused, until it is pressed again. */
  get failure(): string | null {
    return this.#runner.failure;
  }

  /** Whether the verb is running. */
  get busy(): boolean {
    return this.#runner.busy;
  }

  /** Presses the verb. Says whether it worked; a refusal keeps the form
   * open with the error. Pressed again while it runs, it does nothing. */
  async submit(): Promise<boolean> {
    if (!(await this.#runner.run(this.#apply))) return false;
    this.#done();
    return true;
  }

  /** Cancels the form, unless its verb is running. */
  cancel(): void {
    if (!this.busy) this.#cancel();
  }

  /** The box's keydown handler: Enter in a single-line field presses the
   * verb; Esc clears a field you've typed in, and from an empty one (or a
   * select) cancels the form (rule 16). */
  keydown = async (event: KeyboardEvent): Promise<void> => {
    if (event.isComposing || event.defaultPrevented) return;
    const target = event.target as FormField | null;
    if (event.key === "Enter" && target && singleLine(target)) {
      event.preventDefault();
      await this.submit();
    } else if (event.key === "Escape") {
      markHandled(event);
      if (target && typesText(target) && target.value !== "") {
        target.value = "";
        target.dispatchEvent?.(new Event("input", { bubbles: true }));
      } else {
        this.cancel();
      }
    }
  };
}

function singleLine(field: FormField): boolean {
  return field.tagName === "INPUT" && !NOT_TEXT.has(field.type ?? "text");
}

function typesText(field: FormField): boolean {
  return singleLine(field) || field.tagName === "TEXTAREA";
}
