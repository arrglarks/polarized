<!--
  The modal `<dialog>` every dialog draws itself in: its heading, look, and
  Esc through `shell`, which also opens it and gives focus back. Buttons go
  in a `.actions` row at the end of `children`.
-->
<script lang="ts">
  import type { Snippet } from "svelte";
  import type { DialogShell } from "./dialogShell.svelte";

  let {
    title,
    shell,
    width = "30rem",
    children,
  }: {
    title: string;
    shell: DialogShell;
    width?: string;
    children: Snippet;
  } = $props();

  const id = $props.id();
  const titleId = `${id}-title`;
  let dialog: HTMLDialogElement;

  $effect(() => {
    shell.open(dialog);
  });
</script>

<dialog
  bind:this={dialog}
  class="nokey"
  style:width="min({width}, calc(100vw - 2rem))"
  oncancel={shell.cancel}
  onkeydown={shell.keydown}
  aria-labelledby={titleId}
>
  <h2 id={titleId}>{title}</h2>
  {@render children()}
</dialog>

<style>
  dialog {
    border: 1px solid var(--border);
    border-radius: 10px;
    background: var(--surface);
    color: var(--text);
    padding: 1.25rem;
  }

  dialog::backdrop {
    background: rgb(0 0 0 / 0.4);
  }

  h2 {
    margin: 0 0 1rem;
    font-size: 1.15rem;
  }

  dialog :global(.actions) {
    display: flex;
    flex-wrap: wrap;
    justify-content: flex-end;
    gap: 0.5rem;
    margin-top: 1.25rem;
  }
</style>
