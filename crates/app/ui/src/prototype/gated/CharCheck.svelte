<script lang="ts">
  // PROTOTYPE (#181): one of your characters against a policy, checked
  // locally: passes / not allowed / can't check.
  import { affiliationText, ownGate, type Character, type Policy } from "./state.svelte";

  let { c, policy }: { c: Character; policy: Policy } = $props();
  const g = $derived(ownGate(c, policy));
</script>

<span class="check" data-kind={g.kind}>
  {#if g.kind === "passes" || g.kind === "grace"}✓{:else}✗{/if}
  <span class="aff">{affiliationText(c.corp)}</span>
  {#if g.kind === "notAllowed"}· not allowed{:else if g.kind === "unverifiable"}· can't check now{/if}
</span>

<style>
  .check {
    font-size: 0.85rem;
  }
  .check[data-kind="passes"],
  .check[data-kind="grace"] {
    color: var(--accent);
  }
  .check[data-kind="notAllowed"],
  .check[data-kind="unverifiable"] {
    color: var(--danger);
  }
  .aff {
    color: var(--muted);
  }
</style>
