import { formatSigId, sigIdPrefix } from "./sigId";

/**
 * Shapes what is typed or pasted into `input` as a sig ID (#312), with
 * `formatSigId`. Use it as `{@attach sigIdInput}` on an `<input>`.
 *
 * Each change goes through `execCommand("insertText")` rather than setting
 * the value, so it lands on the field's own undo stack and Cmd/Ctrl+Z still
 * works there (ADR 0016 rule 23). It fires `input`, so `bind:value` keeps up.
 */
export function sigIdInput(input: HTMLInputElement) {
  /** Whether the field is being written by us, not typed into. */
  let writing = false;

  function write(value: string, caret: number) {
    if (value !== input.value) {
      writing = true;
      try {
        input.select();
        // An empty text inserts nothing, so clear the field with "delete".
        if (value) document.execCommand("insertText", false, value);
        else document.execCommand("delete");
      } finally {
        writing = false;
      }
    }
    input.setSelectionRange(caret, caret);
  }

  function beforeinput(event: InputEvent) {
    // Composing text can't be cancelled; `input` catches it afterwards.
    if (writing || !event.cancelable || !/^(insert|delete)/.test(event.inputType)) return;
    event.preventDefault();
    const { value } = input;
    const next = formatSigId({
      value,
      start: input.selectionStart ?? value.length,
      end: input.selectionEnd ?? value.length,
      inputType: event.inputType,
      data: event.data ?? event.dataTransfer?.getData("text/plain") ?? null,
    });
    if (next) write(next.value, next.caret);
  }

  // A change the formatter didn't see, such as composed text.
  function oninput() {
    if (writing) return;
    const value = sigIdPrefix(input.value);
    if (value !== input.value) write(value, value.length);
  }

  input.addEventListener("beforeinput", beforeinput);
  input.addEventListener("input", oninput);
  return () => {
    input.removeEventListener("beforeinput", beforeinput);
    input.removeEventListener("input", oninput);
  };
}
