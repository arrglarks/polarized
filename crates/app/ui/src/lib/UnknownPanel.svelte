<script lang="ts">
  // The unknown-system panel (#102, spec #100 §3.4), read-only for now.
  // Opening it doesn't change the selected system, so pastes still go to
  // the system the signature is in.
  import type { UnknownSystem } from "./bindings";

  let {
    unknown,
    systemName,
    onSelectSystem,
    onClose,
  }: {
    unknown: UnknownSystem;
    systemName: string;
    onSelectSystem: () => void;
    onClose: () => void;
  } = $props();
</script>

<aside aria-label="Unknown system through {unknown.sig_id}">
  <header>
    <h2>Unknown system</h2>
    <button class="close" onclick={onClose} aria-label="Close">×</button>
  </header>
  <p class="via">
    Through <code>{unknown.sig_id}</code> in
    <button class="link" onclick={onSelectSystem}>{systemName}</button>
  </p>
  <dl>
    <dt>Hole type</dt>
    <dd>not known yet</dd>
  </dl>
</aside>

<style>
  aside {
    display: grid;
    align-content: start;
    gap: 0.75rem;
    padding: 0.75rem 1rem;
    border-left: 1px solid var(--border);
    background: var(--surface);
    overflow-y: auto;
  }

  header {
    display: flex;
    align-items: center;
  }

  h2 {
    flex: 1;
    margin: 0;
    font-size: 1.15rem;
    font-style: italic;
  }

  .close {
    border: none;
    font-size: 1.2rem;
    padding: 0 0.4rem;
  }

  .via {
    margin: 0;
    color: var(--muted);
    font-size: 0.9rem;
  }

  code {
    font-weight: 700;
    color: var(--text);
  }

  .link {
    border: none;
    background: none;
    padding: 0;
    font: inherit;
    color: var(--accent);
    text-decoration: underline;
    cursor: pointer;
  }

  dl {
    display: grid;
    grid-template-columns: auto 1fr;
    gap: 0.25rem 0.75rem;
    margin: 0;
    font-size: 0.9rem;
  }

  dt {
    color: var(--muted);
  }

  dd {
    margin: 0;
  }
</style>
