<script lang="ts">
  // Creating a map: its name and who can join. A gated map's corps and
  // alliances are fixed for its life (ADR 0014). Enter in Name creates it.
  import { commands, type PolicyEntity } from "./bindings";
  import Dialog from "./Dialog.svelte";
  import type { Focusable } from "./focusFallback";
  import { ANONYMITY_WARNING, canCreate, policyIds } from "./gated";
  import { MAP_NAME_MAX_BYTES, mapNameProblem } from "./mapName";
  import PolicyPicker from "./PolicyPicker.svelte";

  let { opener, onClose }: { opener: Focusable | null; onClose: () => void } = $props();

  let name = $state("");
  let gated = $state(false);
  let policy = $state.raw<PolicyEntity[]>([]);

  const problem = $derived(name === "" ? null : mapNameProblem(name));

  // Rust says, in a notice, to switch a character on for a gated map.
  const create = () =>
    gated ? commands.createGatedMap(name, policyIds(policy)) : commands.createMap(name);
</script>

<Dialog
  title="Create a map"
  verb="Create"
  busyVerb="Creating…"
  canSubmit={canCreate(name, gated, policy)}
  submit={create}
  {opener}
  {onClose}
>
  {#snippet children({ failed, errorId })}
    <label>
      Name
      <!-- svelte-ignore a11y_autofocus -->
      <input
        bind:value={name}
        autofocus
        required
        aria-invalid={problem !== null || failed}
        aria-describedby={failed ? `create-name-help ${errorId}` : "create-name-help"}
      />
    </label>
    <p id="create-name-help" class:problem={problem !== null}>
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
  {/snippet}
</Dialog>

<style>
  label {
    display: grid;
    gap: 0.3rem;
  }

  input:not([type="radio"]) {
    font: inherit;
    color: inherit;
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

  .problem {
    color: var(--danger);
  }
</style>
