import { formatSigId, sigIdPrefix } from "./sigId";

/**
 * Shapes what is typed or pasted into `input` as a sig ID (#312), with
 * `formatSigId`. Use it as `use:sigIdInput` on an `<input>`. Every change
 * it makes fires `input`, so `bind:value` keeps up with what the field shows.
 */
export function sigIdInput(input: HTMLInputElement) {
  function shown(value: string, caret: number) {
    input.value = value;
    input.setSelectionRange(caret, caret);
    input.dispatchEvent(new Event("input", { bubbles: true }));
  }

  function beforeinput(event: InputEvent) {
    // Composing text can't be cancelled; `input` catches it afterwards.
    if (!event.cancelable || !/^(insert|delete)/.test(event.inputType)) return;
    event.preventDefault();
    const { value } = input;
    const next = formatSigId({
      value,
      start: input.selectionStart ?? value.length,
      end: input.selectionEnd ?? value.length,
      inputType: event.inputType,
      data: event.data ?? event.dataTransfer?.getData("text/plain") ?? null,
    });
    if (next) shown(next.value, next.caret);
  }

  // A change the formatter didn't see, such as undo or composed text.
  function oninput() {
    const value = sigIdPrefix(input.value);
    if (value !== input.value) shown(value, value.length);
  }

  input.addEventListener("beforeinput", beforeinput);
  input.addEventListener("input", oninput);
  return {
    destroy() {
      input.removeEventListener("beforeinput", beforeinput);
      input.removeEventListener("input", oninput);
    },
  };
}
