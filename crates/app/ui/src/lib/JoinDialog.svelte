<script lang="ts">
  import { commands } from "./bindings";
  import { errorMessage } from "./errors";
  import { canJoin } from "./sharing";

  let { onClose }: { onClose: () => void } = $props();

  let invite = $state("");
  let failure = $state<string | null>(null);
  let busy = $state(false);
  let dialog: HTMLDialogElement;

  $effect(() => {
    dialog.showModal();
  });

  async function submit(event: SubmitEvent) {
    event.preventDefault();
    if (!canJoin(invite) || busy) return;
    busy = true;
    failure = null;
    try {
      await commands.joinMap(invite);
      onClose();
    } catch (e) {
      failure = errorMessage(e);
    } finally {
      busy = false;
    }
  }
</script>

<dialog bind:this={dialog} onclose={onClose} aria-labelledby="join-title" class="join-dialog">
  <form onsubmit={submit}>
    <h2 id="join-title">Join a map</h2>
    <label>
      Invite
      <!-- svelte-ignore a11y_autofocus -->
      <textarea
        bind:value={invite}
        autofocus
        rows="4"
        spellcheck="false"
        placeholder="polarized:…"
        aria-invalid={failure !== null}
        aria-describedby="join-help"
      ></textarea>
    </label>
    <p id="join-help">
      Paste the invite a member of the map sent you. The map arrives with the
      first sync with a member who is online.
    </p>
    {#if failure}
      <p class="error" role="alert">{failure}</p>
    {/if}
    <div class="actions">
      <button type="button" onclick={() => dialog.close()}>Cancel</button>
      <button type="submit" class="primary" disabled={busy || !canJoin(invite)}>
        {busy ? "Joining…" : "Join"}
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

  label {
    display: grid;
    gap: 0.3rem;
  }

  textarea {
    font: inherit;
    font-family: ui-monospace, monospace;
    font-size: 0.85rem;
    color: inherit;
    padding: 0.4rem 0.5rem;
    border: 1px solid var(--border);
    border-radius: 6px;
    background: var(--bg);
    resize: vertical;
    word-break: break-all;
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
