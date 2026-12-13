<script lang="ts">
  // PROTOTYPE (#181): a fixed policy, as a joiner or member sees it. Names
  // come from ESI; while it's unreachable only IDs are shown.
  import { entity, policyNames, proto, type Policy } from "./state.svelte";

  let { policy, resolving = false }: { policy: Policy; resolving?: boolean } = $props();
  const names = $derived(policyNames(policy));
</script>

<ul class="policy">
  {#each policy as id, i (id)}
    <li>
      <span class="kind">{entity(id).kind === "corp" ? "Corp" : "Alliance"}</span>
      {resolving ? "…" : names[i]}
    </li>
  {/each}
</ul>
{#if proto.esiDown !== null}
  <p class="note">Can't reach the EVE servers for the names, so only their IDs are shown.</p>
{/if}

<style>
  .policy {
    display: grid;
    gap: 0.15rem;
    margin: 0.3rem 0 0;
    padding: 0;
    list-style: none;
  }
  .kind {
    display: inline-block;
    min-width: 4.5rem;
    font-size: 0.7rem;
    text-transform: uppercase;
    color: var(--muted);
  }
  .note {
    margin: 0.3rem 0 0;
    font-size: 0.8rem;
    color: var(--muted);
  }
</style>
