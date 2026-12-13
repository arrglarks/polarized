<script lang="ts">
  // Creating a map: its name and who can join. A gated map's corps and
  // alliances are fixed for its life (ADR 0014).
  import { commands, type PolicyEntity } from "./bindings";
  import { errorMessage } from "./errors";
  import { ANONYMITY_WARNING, canCreate, policyIds } from "./gated";
  import { MAP_NAME_MAX_BYTES, mapNameProblem } from "./mapName";
  import PolicyPicker from "./PolicyPicker.svelte";

  let { onClose }: { onClose: () => void } = $props();

  let name = $state("");
  let gated = $state(false);
  let policy = $state.raw<PolicyEntity[]>([]);
  let failure = $state<string | null>(null);
  let busy = $state(false);
  let dialog: HTMLDialogElement;

  const problem = $derived(name === "" ? null : mapNameProblem(name));
  const ok = $derived(canCreate(name, gated, policy));

  $effect(() => {
    dialog.showModal();
  });

  async function submit(event: SubmitEvent) {
    event.preventDefault();
    if (!ok || busy) return;
    busy = true;
    failure = null;
    try {
      // Rust says, in a notice, to switch a character on for a gated map.
      if (gated) await commands.createGatedMap(name, policyIds(policy));
      else await commands.createMap(name);
      onClose();
    } catch (e) {
      failure = errorMessage(e);
    } finally {
      busy = false;
    }
  }
</script>

<dialog bind:this={dialog} onclose={onClose} aria-labelledby="create-title">
  <form onsubmit={submit}>
    <h2 id="create-title">Create a map</h2>
    <label>
      Name
      <!-- svelte-ignore a11y_autofocus -->
      <input
        bind:value={name}
        autofocus
        required
        aria-invalid={problem !== null}
        aria-describedby="create-name-help"
      />
    </label>
    <p id="create-name-help" class:error={problem !== null}>
      {problem ?? `Up to ${MAP_NAME_MAX_BYTES} bytes. Everyone on the map sees it.`}
    </p>
    <fieldset>
      <legend>Who can join</legend>
      <label class="choice">
        <input type="radio" bind:group={gated} value={false} /> Anyone with an invite
      </label>
      <label class="choice">
        <input type="radio" bind:group={gated} value={true} /> Only characters in these
        corps and alliances
      </label>
    </fieldset>
    {#if gated}
      <div class="gated">
        <PolicyPicker bind:policy />
        <p>This is fixed for the map's life. To change it later, you move to a new map.</p>
        <p class="warning">{ANONYMITY_WARNING}</p>
      </div>
    {/if}
    {#if failure}
      <p class="error" role="alert">{failure}</p>
    {/if}
    <div class="actions">
      <button type="button" onclick={() => dialog.close()}>Cancel</button>
      <button type="submit" class="primary" disabled={busy || !ok}>Create</button>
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
    width: min(32rem, calc(100vw - 2rem));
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

  input:not([type="radio"]) {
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

  fieldset {
    display: grid;
    gap: 0.3rem;
    margin: 1rem 0 0;
    padding: 0;
    border: none;
  }

  legend {
    margin-bottom: 0.3rem;
  }

  .choice {
    display: flex;
    align-items: center;
    gap: 0.4rem;
  }

  .gated {
    margin: 0.5rem 0 0 1.5rem;
  }

  .warning {
    color: var(--text);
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
