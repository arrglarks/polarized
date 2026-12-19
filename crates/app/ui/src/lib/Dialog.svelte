<script lang="ts">
  // The dialog shell (spec #316 §1.9): a modal with a heading, its fields,
  // an error line, then Cancel and the verb. Only Join and Create are
  // dialogs (ADR 0016 rule 2). The verb runs `submit`; the dialog closes on
  // success and keeps what was typed, with the error, on failure.
  import type { Snippet } from "svelte";
  import { DialogShell } from "./dialogShell.svelte";
  import type { Focusable } from "./focusFallback";

  let {
    title,
    verb,
    busyVerb,
    canSubmit,
    submit,
    opener,
    onClose,
    children,
  }: {
    title: string;
    /** The verb button's label, as "Join". */
    verb: string;
    /** Its label while the command runs, as "Joining…". */
    busyVerb: string;
    /** Whether the verb can be pressed yet. */
    canSubmit: boolean;
    /** The command the verb runs. */
    submit: () => Promise<unknown>;
    /** The control that opened the dialog: focus goes back to it. */
    opener: Focusable | null;
    onClose: () => void;
    /** The fields. `errorId` is the error line's id, for `aria-describedby`. */
    children: Snippet<[{ failed: boolean; errorId: string }]>;
  } = $props();

  const id = $props.id();
  const titleId = `${id}-title`;
  const errorId = `${id}-error`;

  const shell = new DialogShell({
    get opener() {
      return opener;
    },
    onClose: () => onClose(),
  });
  let dialog: HTMLDialogElement;

  $effect(() => {
    shell.open(dialog);
  });

  function onsubmit(event: SubmitEvent) {
    event.preventDefault();
    if (!canSubmit) return;
    void shell.run(submit);
  }
</script>

<dialog
  bind:this={dialog}
  class="nokey"
  oncancel={shell.cancel}
  onkeydown={shell.keydown}
  aria-labelledby={titleId}
>
  <form {onsubmit}>
    <h2 id={titleId}>{title}</h2>
    {@render children({ failed: shell.failure !== null, errorId })}
    {#if shell.failure}
      <p class="error" role="alert" id={errorId}>{shell.failure}</p>
    {/if}
    <div class="actions">
      <button type="button" onclick={shell.dismiss} disabled={shell.busy}>Cancel</button>
      <button type="submit" class="primary" disabled={shell.busy || !canSubmit}>
        {shell.busy ? busyVerb : verb}
      </button>
    </div>
  </form>
</dialog>

<style>
  dialog {
    border: 1px solid var(--border);
    border-radius: 10px;
    background: var(--surface);
    color: var(--text);
    padding: 1.25rem;
    width: min(30rem, calc(100vw - 2rem));
  }

  dialog::backdrop {
    background: rgb(0 0 0 / 0.4);
  }

  h2 {
    margin: 0 0 1rem;
    font-size: 1.15rem;
  }

  .error {
    margin: 0.4rem 0 0;
    font-size: 0.85rem;
    color: var(--danger);
  }

  .actions {
    display: flex;
    flex-wrap: wrap;
    justify-content: flex-end;
    gap: 0.5rem;
    margin-top: 1.25rem;
  }
</style>
