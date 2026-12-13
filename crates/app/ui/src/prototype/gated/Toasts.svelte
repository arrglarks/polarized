<script lang="ts">
  // PROTOTYPE (#181): gating messages as the app's notices.
  import { dismiss, proto } from "./state.svelte";
</script>

<ul class="toasts" aria-live="polite">
  {#each proto.toasts as t (t.id)}
    <li data-level={t.level}>
      <span>{t.text}</span>
      <button onclick={() => dismiss(t.id)} aria-label="Dismiss">×</button>
    </li>
  {/each}
</ul>

<style>
  .toasts {
    position: fixed;
    right: 1rem;
    bottom: 6rem;
    z-index: 20;
    display: grid;
    gap: 0.5rem;
    margin: 0;
    padding: 0;
    list-style: none;
    max-width: min(28rem, calc(100vw - 2rem));
  }
  li {
    display: flex;
    align-items: start;
    gap: 0.75rem;
    padding: 0.6rem 0.8rem;
    border: 1px solid var(--border);
    border-left: 4px solid var(--accent);
    border-radius: 6px;
    background: var(--surface);
  }
  li[data-level="warn"] {
    border-left-color: var(--eol-4h);
  }
  li[data-level="bad"] {
    border-left-color: var(--danger);
  }
  span {
    flex: 1;
  }
  button {
    border: none;
    padding: 0 0.25rem;
    background: none;
  }
</style>
