<script lang="ts">
  // Installation settings. So far only the EOL threshold: how long before
  // a wormhole's estimated expiry it shows as end of life.
  import { commands } from "./bindings";
  import { errorMessage } from "./errors";

  let {
    eolThresholdMinutes,
    onClose,
  }: { eolThresholdMinutes: number; onClose: () => void } = $props();

  // svelte-ignore state_referenced_locally
  let hours = $state(Math.floor(eolThresholdMinutes / 60));
  // svelte-ignore state_referenced_locally
  let minutes = $state(eolThresholdMinutes % 60);
  let failure = $state<string | null>(null);
  let busy = $state(false);
  let dialog: HTMLDialogElement;

  const total = $derived(Number(hours) * 60 + Number(minutes));
  const valid = $derived(Number.isInteger(total) && total >= 1 && total <= 24 * 60);

  $effect(() => {
    dialog.showModal();
  });

  async function submit(event: SubmitEvent) {
    event.preventDefault();
    if (!valid || busy) return;
    busy = true;
    failure = null;
    try {
      await commands.setEolThreshold(total);
      dialog.close();
    } catch (e) {
      failure = errorMessage(e);
    } finally {
      busy = false;
    }
  }
</script>

<dialog bind:this={dialog} onclose={onClose} aria-labelledby="settings-title">
  <form onsubmit={submit}>
    <h2 id="settings-title">Settings</h2>
    <fieldset>
      <legend>EOL threshold</legend>
      <div class="fields">
        <label>
          <input type="number" min="0" max="24" bind:value={hours} /> h
        </label>
        <label>
          <input type="number" min="0" max="59" bind:value={minutes} /> min
        </label>
      </div>
      <p>
        A wormhole shows as end of life this long before its estimated
        expiry, and a reported EOL expires this long after the report. In
        game, EOL means under 4 hours left.
      </p>
    </fieldset>
    {#if failure}
      <p class="error" role="alert">{failure}</p>
    {/if}
    <div class="actions">
      <button type="button" onclick={() => dialog.close()}>Cancel</button>
      <button type="submit" class="primary" disabled={busy || !valid}>
        Save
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

  fieldset {
    border: none;
    margin: 0;
    padding: 0;
  }

  legend {
    padding: 0;
    margin-bottom: 0.4rem;
  }

  .fields {
    display: flex;
    gap: 1rem;
  }

  input {
    width: 4.5rem;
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
