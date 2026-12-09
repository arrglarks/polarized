<script lang="ts">
  // PROTOTYPE (#73): the side panel for an open unknown system, with the
  // "Leads to" search from #72. Opening it does NOT change the selected
  // system (the paste target).
  import { agoText } from "../../lib/ago";
  import { clock } from "../../lib/clock.svelte";
  import { SEARCHABLE, type Unknown } from "./stub";

  let {
    u,
    systemName,
    onResolve,
    onSelectSystem,
    onClose,
  }: {
    u: Unknown;
    systemName: string;
    onResolve: (target: (typeof SEARCHABLE)[number]) => void;
    onSelectSystem: () => void;
    onClose: () => void;
  } = $props();

  let query = $state("");
  const hits = $derived(
    query.trim() === ""
      ? []
      : SEARCHABLE.filter(
          (s) => s.id !== u.system && s.name.toLowerCase().includes(query.trim().toLowerCase()),
        ),
  );
</script>

<aside class="panel">
  <header>
    <h2>Unknown system</h2>
    <button class="x" onclick={onClose} aria-label="Close">×</button>
  </header>
  <p class="via">
    Through <code>{u.sig_id}</code> in
    <button class="link" onclick={onSelectSystem}>{systemName}</button>
  </p>
  <dl>
    <dt>Hole type</dt>
    <dd>{u.hole_type ?? "not known yet"}</dd>
    <dt>Leads to class</dt>
    <dd>{u.leads_to ?? (u.hole_type === "K162" ? "anywhere (K162)" : "?")}</dd>
    <dt>First seen</dt>
    <dd>{agoText(u.first_seen, clock.now)} ago</dd>
    {#if u.eol}<dt>EOL</dt><dd class="eol">reported {agoText(u.eol, clock.now)} ago</dd>{/if}
    {#if u.mass}<dt>Mass</dt><dd>{u.mass}</dd>{/if}
  </dl>

  <label class="leads">
    Leads to
    <input bind:value={query} placeholder="Search a system…" />
  </label>
  {#if hits.length > 0}
    <ul class="hits">
      {#each hits as h (h.id)}
        <li><button onclick={() => onResolve(h)}>{h.name} <small>{h.class}</small></button></li>
      {/each}
    </ul>
  {/if}
  <p class="note">
    Pastes still go to the selected system. An unknown system can't be selected:
    it has no signatures of its own.
  </p>
</aside>

<style>
  .panel {
    border-left: 1px solid var(--border);
    padding: 0.75rem 1rem;
    overflow: auto;
    background: var(--surface);
  }
  header {
    display: flex;
    justify-content: space-between;
    align-items: center;
  }
  h2 {
    margin: 0;
    font-size: 1rem;
    font-style: italic;
  }
  .x,
  .link {
    all: unset;
    cursor: pointer;
  }
  .link {
    color: var(--accent);
    text-decoration: underline;
  }
  .via {
    margin: 0.25rem 0 0.75rem;
    color: var(--muted);
  }
  dl {
    display: grid;
    grid-template-columns: auto 1fr;
    gap: 0.25rem 0.75rem;
    font-size: 0.9rem;
    margin: 0 0 1rem;
  }
  dt {
    color: var(--muted);
  }
  dd {
    margin: 0;
  }
  .eol {
    color: var(--eol);
  }
  .leads {
    display: grid;
    gap: 0.25rem;
    font-weight: 600;
  }
  input {
    font: inherit;
    padding: 0.3rem 0.5rem;
  }
  .hits {
    list-style: none;
    margin: 0.25rem 0;
    padding: 0;
    border: 1px solid var(--border);
  }
  .hits button {
    all: unset;
    display: block;
    width: 100%;
    padding: 0.25rem 0.5rem;
    cursor: pointer;
  }
  .hits button:hover {
    background: color-mix(in srgb, var(--accent) 15%, transparent);
  }
  .note {
    font-size: 0.8rem;
    color: var(--muted);
  }
</style>
