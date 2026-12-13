<script lang="ts">
  // PROTOTYPE (#181): choosing a gated map's corps and alliances. Names are
  // resolved with public ESI (`/universe/ids`), which matches exact names
  // only, so it offers your own characters' corps and alliances first.
  import { DIRECTORY, entity, entityText, POLICY_MAX, proto, type Policy } from "./state.svelte";

  let { policy = $bindable() }: { policy: Policy } = $props();

  let text = $state("");
  let busy = $state(false);
  let problem = $state<string | null>(null);

  const suggestions = $derived.by(() => {
    const ids = new Set<number>();
    for (const c of proto.chars) {
      const corp = entity(c.corp);
      if (corp.id !== 1000044) ids.add(corp.id);
      if (corp.alliance) ids.add(corp.alliance);
    }
    return [...ids].filter((id) => !policy.includes(id)).map(entity);
  });

  function add(id: number) {
    if (policy.includes(id) || policy.length >= POLICY_MAX) return;
    policy = [...policy, id];
  }

  async function lookup(event: Event) {
    event.preventDefault();
    const name = text.trim();
    if (!name) return;
    busy = true;
    problem = null;
    await new Promise((r) => setTimeout(r, 450));
    busy = false;
    if (proto.esiDown !== null) {
      problem = "Can't reach the EVE servers to look that up. Try again in a moment.";
      return;
    }
    const found = DIRECTORY.filter(
      (e) => e.name.toLowerCase() === name.toLowerCase() || e.ticker.toLowerCase() === name.toLowerCase(),
    );
    if (found.length === 0) {
      problem = `No corporation or alliance is called “${name}”. EVE needs the exact name.`;
      return;
    }
    for (const e of found) add(e.id);
    text = "";
  }
</script>

<div class="picker">
  {#if policy.length > 0}
    <ul class="chips">
      {#each policy as id (id)}
        {@const e = entity(id)}
        <li class={e.kind}>
          <span class="kind">{e.kind === "corp" ? "Corp" : "Alliance"}</span>
          {entityText(e)}
          <button type="button" aria-label="Remove {e.name}" onclick={() => (policy = policy.filter((x) => x !== id))}>×</button>
        </li>
      {/each}
    </ul>
  {/if}

  {#if suggestions.length > 0 && policy.length < POLICY_MAX}
    <div class="suggest">
      <span>Your characters':</span>
      {#each suggestions as e (e.id)}
        <button type="button" onclick={() => add(e.id)}>+ {entityText(e)}</button>
      {/each}
    </div>
  {/if}

  <div class="lookup">
    <input
      bind:value={text}
      placeholder="Exact corp or alliance name"
      disabled={policy.length >= POLICY_MAX}
      onkeydown={(e) => e.key === "Enter" && lookup(e)}
    />
    <button type="button" onclick={lookup} disabled={busy || !text.trim() || policy.length >= POLICY_MAX}>
      {busy ? "Looking up…" : "Add"}
    </button>
  </div>
  <p class="count" class:error={problem !== null}>
    {problem ?? `${policy.length} of ${POLICY_MAX}. A character passes if its corp, or its corp's alliance, is listed.`}
  </p>
</div>

<style>
  .picker {
    display: grid;
    gap: 0.4rem;
  }
  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: 0.3rem;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .chips li {
    display: flex;
    align-items: center;
    gap: 0.3rem;
    padding: 0.15rem 0.2rem 0.15rem 0.5rem;
    border: 1px solid var(--border);
    border-radius: 999px;
    font-size: 0.85rem;
  }
  .chips li.alliance {
    border-color: var(--accent);
  }
  .kind {
    font-size: 0.7rem;
    text-transform: uppercase;
    color: var(--muted);
  }
  .chips button {
    border: none;
    background: none;
    padding: 0 0.3rem;
  }
  .suggest {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.3rem;
    font-size: 0.85rem;
    color: var(--muted);
  }
  .suggest button {
    font-size: 0.8rem;
    padding: 0.1rem 0.45rem;
    border-radius: 999px;
  }
  .lookup {
    display: flex;
    gap: 0.4rem;
  }
  .lookup input {
    flex: 1;
    font: inherit;
    padding: 0.3rem 0.5rem;
    border: 1px solid var(--border);
    border-radius: 6px;
    background: var(--bg);
    color: inherit;
  }
  .count {
    margin: 0;
    font-size: 0.8rem;
    color: var(--muted);
  }
  .error {
    color: var(--danger);
  }
</style>
