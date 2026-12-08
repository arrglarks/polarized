<script lang="ts">
  import { MAP_NAME_MAX_BYTES, mapNameProblem } from "./mapName";
  import { errorMessage } from "./errors";

  let {
    title,
    submitLabel,
    initial = "",
    onSubmit,
    onClose,
  }: {
    title: string;
    submitLabel: string;
    initial?: string;
    /** Rejects with a command error to keep the dialog open and show it. */
    onSubmit: (name: string) => Promise<unknown>;
    onClose: () => void;
  } = $props();

  // svelte-ignore state_referenced_locally
  let name = $state(initial);
  let failure = $state<string | null>(null);
  let busy = $state(false);
  let dialog: HTMLDialogElement;

  const problem = $derived(name === "" ? null : mapNameProblem(name));

  $effect(() => {
    dialog.showModal();
  });

  async function submit(event: SubmitEvent) {
    event.preventDefault();
    if (mapNameProblem(name) !== null || busy) return;
    busy = true;
    failure = null;
    try {
      await onSubmit(name);
      onClose();
    } catch (e) {
      failure = errorMessage(e);
    } finally {
      busy = false;
    }
  }
</script>

<dialog bind:this={dialog} onclose={onClose} aria-labelledby="map-name-title">
  <form onsubmit={submit}>
    <h2 id="map-name-title">{title}</h2>
    <label>
      Name
      <!-- svelte-ignore a11y_autofocus -->
      <input
        bind:value={name}
        autofocus
        required
        aria-invalid={problem !== null}
        aria-describedby="map-name-help"
      />
    </label>
    <p id="map-name-help" class:error={problem !== null}>
      {problem ?? `Up to ${MAP_NAME_MAX_BYTES} bytes. Everyone on the map sees it.`}
    </p>
    {#if failure}
      <p class="error" role="alert">{failure}</p>
    {/if}
    <div class="actions">
      <button type="button" onclick={() => dialog.close()}>Cancel</button>
      <button
        type="submit"
        class="primary"
        disabled={busy || mapNameProblem(name) !== null}
      >
        {submitLabel}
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
    width: min(26rem, calc(100vw - 2rem));
  }

  dialog::backdrop {
    background: rgb(0 0 0 / 0.4);
  }

  h2 {
    margin: 0 0 1rem;
    font-size: 1.15rem;
  }

  label {
    display: grid;
    gap: 0.3rem;
  }

  input {
    padding: 0.4rem 0.5rem;
    border: 1px solid var(--border);
    border-radius: 6px;
    background: var(--bg);
  }

  p {
    margin: 0.4rem 0 0;
    color: var(--muted);
    font-size: 0.85rem;
  }

  .error {
    color: var(--danger);
  }

  .actions {
    display: flex;
    justify-content: flex-end;
    gap: 0.5rem;
    margin-top: 1.25rem;
  }
</style>
