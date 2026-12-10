<script lang="ts">
  import { commands, type SystemHit } from "./bindings";

  let {
    placeholder = "Find a system",
    actionLabel,
    search: find = commands.searchSystems,
    quickPicks = false,
    onPick,
  }: {
    placeholder?: string;
    actionLabel: string;
    /** Finds the systems to offer for a query; any system by default. */
    search?: (query: string) => Promise<SystemHit[]>;
    /** Asks `search` with an empty query too, when the box gets focus, for
     * the systems it offers before anything is typed. */
    quickPicks?: boolean;
    /** Called with the chosen system; the box clears afterwards. */
    onPick: (hit: SystemHit) => void | Promise<void>;
  } = $props();

  let query = $state("");
  let hits = $state.raw<SystemHit[]>([]);
  let asked = 0;

  async function search() {
    const ask = ++asked;
    const found = query.trim() === "" && !quickPicks ? [] : await find(query);
    // Only the newest search's answer counts.
    if (ask === asked) hits = found;
  }

  async function pick(hit: SystemHit) {
    query = "";
    hits = [];
    await onPick(hit);
  }

  function submit(event: SubmitEvent) {
    event.preventDefault();
    if (hits.length > 0) pick(hits[0]);
  }
</script>

<form class="search" onsubmit={submit}>
  <input
    type="search"
    bind:value={query}
    oninput={search}
    onfocus={() => quickPicks && search()}
    {placeholder}
    aria-label={placeholder}
    autocomplete="off"
    spellcheck="false"
  />
  {#if hits.length > 0}
    <ul role="listbox" aria-label="Systems">
      {#each hits as hit (hit.id)}
        <li>
          <button type="button" onclick={() => pick(hit)}>
            <b>{hit.class ?? "?"}</b>
            {hit.name}
            <span class="region">{hit.region ?? ""}</span>
            <span class="action">{actionLabel}</span>
          </button>
        </li>
      {/each}
    </ul>
  {/if}
</form>

<style>
  .search {
    position: relative;
  }

  input {
    width: 100%;
    padding: 0.3rem 0.5rem;
    border: 1px solid var(--border);
    border-radius: 6px;
    background: var(--surface);
  }

  ul {
    position: absolute;
    z-index: 10;
    left: 0;
    right: 0;
    margin: 2px 0 0;
    padding: 0;
    list-style: none;
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: 6px;
    max-height: 18rem;
    overflow-y: auto;
  }

  li button {
    display: flex;
    gap: 0.4rem;
    width: 100%;
    border: none;
    border-radius: 0;
    text-align: left;
    white-space: nowrap;
  }

  li button:hover,
  li button:focus-visible {
    background: var(--bg);
  }

  .region {
    color: var(--muted);
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .action {
    margin-left: auto;
    color: var(--accent);
  }
</style>
