<script lang="ts">
  import { commands, type MapEntry } from "./bindings";
  import { DialogCommand } from "./dialogCommand.svelte";

  let { map, onClose }: { map: MapEntry; onClose: () => void } = $props();

  const command = new DialogCommand(() => onClose());
  let dialog: HTMLDialogElement;

  $effect(() => {
    dialog.showModal();
  });

  async function leave(event: SubmitEvent) {
    event.preventDefault();
    await command.run(() => commands.leaveMap(map.map_id));
  }
</script>

<dialog bind:this={dialog} onclose={onClose} oncancel={command.cancel} onkeydown={command.keydown} aria-labelledby="leave-title" class="leave-dialog">
  <form onsubmit={leave}>
    <h2 id="leave-title">Leave “{map.name}”?</h2>
    <p>
      Your copy of the map is deleted from this computer. The other members
      keep theirs and aren't told; to come back, you need a new invite.
    </p>
    {#if command.failure}
      <p class="error" role="alert">{command.failure}</p>
    {/if}
    <div class="actions">
      <button type="button" onclick={() => dialog.close()} disabled={command.busy}>Cancel</button>
      <button type="submit" class="danger" disabled={command.busy}>
        {command.busy ? "Leaving…" : "Leave map"}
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

  p {
    margin: 0.4rem 0 0;
    color: var(--muted);
  }

  .error {
    color: var(--danger);
  }

  .danger {
    border-color: var(--danger);
    background: var(--danger);
    color: var(--surface);
  }

  .actions {
    display: flex;
    justify-content: flex-end;
    gap: 0.5rem;
    margin-top: 1.25rem;
  }
</style>
