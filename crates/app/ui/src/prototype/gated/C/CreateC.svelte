<script lang="ts">
  // PROTOTYPE (#181) C: create on the left, and on the right what someone
  // you invite will see. After creating a gated map the access hub opens to
  // choose your characters.
  import Dialog from "../Dialog.svelte";
  import PolicyList from "../PolicyList.svelte";
  import PolicyPicker from "../PolicyPicker.svelte";
  import { ANONYMITY_WARNING, createMap, proto, type Policy } from "../state.svelte";

  let { onClose }: { onClose: () => void } = $props();
  let name = $state("");
  let gated = $state(false);
  let policy = $state<Policy>([]);
  const ok = $derived(name.trim() !== "" && (!gated || policy.length > 0));

  function submit(e: Event) {
    e.preventDefault();
    if (!ok) return;
    createMap(name.trim(), gated ? policy : null);
    if (gated) proto.hub = true;
    onClose();
  }
</script>

<Dialog title="Create a map" width="52rem" {onClose}>
  <form onsubmit={submit}>
    <div class="cols">
      <div>
        <label class="field">
          Name
          <!-- svelte-ignore a11y_autofocus -->
          <input bind:value={name} autofocus />
        </label>
        <div class="seg" role="radiogroup" aria-label="Who can join">
          <button type="button" class:on={!gated} onclick={() => (gated = false)}>Anyone with an invite</button>
          <button type="button" class:on={gated} onclick={() => (gated = true)}>🔒 Corps & alliances only</button>
        </div>
        {#if gated}
          <PolicyPicker bind:policy />
        {:else}
          <p class="help">Members stay anonymous to each other: they see only what is mapped and shared.</p>
        {/if}
      </div>
      <aside>
        <span class="eyebrow">What people you invite will see</span>
        <div class="card">
          <b>{name.trim() || "Your map"}</b>
          {#if gated}
            <p>🔒 Gated. Only characters in these can join:</p>
            {#if policy.length}<PolicyList {policy} />{:else}<p class="help">Nothing chosen yet.</p>{/if}
            <p class="warning">{ANONYMITY_WARNING}</p>
          {:else}
            <p class="help">Anyone with the invite can join.</p>
          {/if}
        </div>
        {#if gated}
          <p class="help">This can't be changed later. A different list means a new map.</p>
        {/if}
      </aside>
    </div>
    <div class="actions">
      <button type="button" onclick={onClose}>Cancel</button>
      <button type="submit" class="primary" disabled={!ok}>{gated ? "Create and choose characters" : "Create"}</button>
    </div>
  </form>
</Dialog>

<style>
  .cols {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 1.25rem;
  }
  .seg {
    display: flex;
    margin-bottom: 0.75rem;
  }
  .seg button {
    flex: 1;
    border-radius: 0;
  }
  .seg button:first-child {
    border-radius: 6px 0 0 6px;
  }
  .seg button:last-child {
    border-radius: 0 6px 6px 0;
  }
  .seg button.on {
    background: var(--accent);
    color: var(--accent-text);
    border-color: var(--accent);
  }
  aside {
    display: grid;
    align-content: start;
    gap: 0.4rem;
  }
  .eyebrow {
    font-size: 0.75rem;
    text-transform: uppercase;
    color: var(--muted);
  }
  .card {
    padding: 0.75rem;
    border: 1px dashed var(--border);
    border-radius: 8px;
    background: var(--bg);
  }
  .card p {
    margin: 0.4rem 0 0;
  }
</style>
