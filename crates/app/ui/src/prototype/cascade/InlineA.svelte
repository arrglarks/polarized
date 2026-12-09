<script lang="ts">
  // PROTOTYPE (#67) variant A: a removal by hand is confirmed inline, in
  // words, right where the × was clicked. No map highlight.
  import { cancel, confirm, plural, proto, type Pending } from "./state.svelte";
  import Consequences from "./Consequences.svelte";

  let { pending }: { pending: Pending } = $props();
  const p = $derived(pending.preview);
  const root = $derived(p.roots[0]);
</script>

<div class="inline" role="alert">
  {#if p.systems.length === 0}
    <p>
      <strong>{root.sig_id}</strong> is the wormhole to {root.far}. Removing it
      takes only that connection: {root.far} is still reached another way.
    </p>
  {:else}
    <p>
      <strong>{root.sig_id}</strong> is the wormhole to {root.far}. Removing it
      also takes everything only reachable through it:
    </p>
    <Consequences preview={p} />
  {/if}
  <div class="buttons">
    <button class="danger" onclick={() => confirm()}>
      {p.systems.length === 0
        ? "Remove"
        : `Remove ${plural(p.systems.length, "system")}`}
    </button>
    <button onclick={cancel}>Cancel</button>
  </div>
</div>

<style>
  .inline {
    display: grid;
    gap: 0.4rem;
    padding: 0.5rem 0.6rem;
    border: 1px solid var(--border);
    border-left: 4px solid var(--danger);
    border-radius: 6px;
    background: var(--bg);
    font-size: 0.9rem;
  }
  p {
    margin: 0;
  }
  strong {
    font-family: ui-monospace, monospace;
  }
  .buttons {
    display: flex;
    gap: 0.4rem;
  }
  .danger {
    border-color: var(--danger);
    background: var(--danger);
    color: var(--surface);
  }
</style>
