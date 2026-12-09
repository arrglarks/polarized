<script lang="ts">
  // PROTOTYPE (#67) variant A, paste path: the offer itself already says
  // what each missing signature would take, before anything is clicked.
  // Wormholes with a subtree start unticked, so one click removes only the
  // signatures that are safe.
  import { invoke } from "@tauri-apps/api/core";
  import type { MapId, SystemCard } from "../../lib/bindings";
  import type { Preview } from "./mock";
  import { plural, proto } from "./state.svelte";
  import { commands } from "../../lib/bindings";
  import { outcomeText } from "./state.svelte";
  import Consequences from "./Consequences.svelte";

  let { mapId, card }: { mapId: MapId; card: SystemCard } = $props();

  /** One preview per missing signature, to say what each one takes. */
  let each = $state<Record<string, Preview>>({});
  let ticked = $state<Record<string, boolean>>({});
  let total = $state<Preview | null>(null);

  $effect(() => {
    const ids = card.offered_for_removal;
    Promise.all(
      ids.map((id) =>
        invoke<Preview>("prototype_preview", { systemId: card.id, sigIds: [id] }),
      ),
    ).then((ps) => {
      each = Object.fromEntries(ids.map((id, i) => [id, ps[i]]));
      ticked = Object.fromEntries(
        ids.map((id, i) => [id, ps[i].systems.length === 0]),
      );
    });
  });

  const chosen = $derived(card.offered_for_removal.filter((id) => ticked[id]));

  $effect(() => {
    const ids = chosen;
    invoke<Preview>("prototype_preview", { systemId: card.id, sigIds: ids }).then(
      (p) => (total = p),
    );
  });

  async function remove() {
    const ids = chosen;
    const p = total;
    await commands.removeSignatures(mapId, card.id, ids);
    if (p) proto.after = outcomeText(ids, p);
  }

  function label(): string {
    if (!total || chosen.length === 0) return "Remove";
    const extra = total.systems.length;
    return extra === 0
      ? `Remove ${plural(chosen.length, "signature")}`
      : `Remove ${plural(chosen.length, "signature")} and ${plural(extra, "system")}`;
  }
</script>

<div class="offer" role="alert">
  <p>
    {plural(card.offered_for_removal.length, "signature")} weren't in this scan
    — remove them?
  </p>
  <ul>
    {#each card.offered_for_removal as id (id)}
      {@const p = each[id]}
      <li>
        <label>
          <input type="checkbox" bind:checked={ticked[id]} />
          <strong>{id}</strong>
          {#if p && p.roots.length > 0}
            wormhole to {p.roots[0].far}
          {/if}
        </label>
        {#if p && p.roots.length > 0}
          {#if p.systems.length === 0}
            <div class="sub">
              Only the connection goes: {p.roots[0].far} is still reached
              another way.
            </div>
          {:else}
            <div class="sub danger-sub">
              Also takes:
              <Consequences preview={p} compact />
            </div>
          {/if}
        {/if}
      </li>
    {/each}
  </ul>
  <button class="primary" disabled={chosen.length === 0} onclick={remove}>
    {label()}
  </button>
</div>

<style>
  .offer {
    display: grid;
    gap: 0.3rem;
    padding: 0.5rem 0.6rem;
    border: 1px solid var(--border);
    border-left: 4px solid var(--accent);
    border-radius: 6px;
    background: var(--bg);
    font-size: 0.9rem;
  }
  p {
    margin: 0;
  }
  ul {
    display: grid;
    gap: 0.3rem;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  strong {
    font-family: ui-monospace, monospace;
  }
  .sub {
    margin-left: 1.4rem;
    color: var(--muted);
    font-size: 0.85rem;
  }
  .danger-sub {
    color: var(--text);
    border-left: 2px solid var(--danger);
    padding-left: 0.4rem;
  }
  button {
    justify-self: start;
  }
</style>
