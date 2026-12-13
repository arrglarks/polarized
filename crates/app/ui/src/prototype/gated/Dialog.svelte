<script lang="ts">
  // PROTOTYPE (#181): the app's dialog look, for the variants' dialogs.
  import type { Snippet } from "svelte";

  let {
    title,
    width = "32rem",
    onClose,
    children,
  }: { title: string; width?: string; onClose: () => void; children: Snippet } = $props();

  let dialog: HTMLDialogElement;
  $effect(() => {
    dialog.showModal();
  });
</script>

<dialog bind:this={dialog} onclose={onClose} style="width: min({width}, calc(100vw - 2rem))">
  <h2>{title}</h2>
  {@render children()}
</dialog>

<style>
  dialog {
    border: 1px solid var(--border);
    border-radius: 10px;
    background: var(--surface);
    color: var(--text);
    padding: 1.25rem;
    max-height: calc(100vh - 6rem);
  }
  dialog::backdrop {
    background: rgb(0 0 0 / 0.4);
  }
  h2 {
    margin: 0 0 1rem;
    font-size: 1.15rem;
  }
  dialog :global(label.field) {
    display: grid;
    gap: 0.3rem;
    margin-bottom: 0.75rem;
  }
  dialog :global(input:not([type])),
  dialog :global(textarea) {
    font: inherit;
    color: inherit;
    padding: 0.35rem 0.5rem;
    border: 1px solid var(--border);
    border-radius: 6px;
    background: var(--bg);
  }
  dialog :global(textarea) {
    font-family: ui-monospace, monospace;
    font-size: 0.85rem;
    word-break: break-all;
  }
  dialog :global(.help) {
    margin: 0.3rem 0 0;
    color: var(--muted);
    font-size: 0.85rem;
  }
  dialog :global(.warning) {
    margin: 0.75rem 0 0;
    padding: 0.5rem 0.65rem;
    border-left: 4px solid var(--eol-4h);
    background: color-mix(in srgb, var(--eol-4h) 10%, transparent);
    font-size: 0.9rem;
  }
  dialog :global(.actions) {
    display: flex;
    justify-content: flex-end;
    gap: 0.5rem;
    margin-top: 1.25rem;
  }
  dialog :global(.actions .grow) {
    flex: 1;
  }
</style>
