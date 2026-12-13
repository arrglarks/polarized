<script lang="ts">
  // Choosing a gated map's corps and alliances. Public ESI has no name
  // search, so a name must be exact (as EVE matches it: any case, or a
  // ticker); your own characters' corps and alliances are offered first.
  // A name that matches several is offered as a choice.
  import { onMount } from "svelte";
  import { commands, type PolicyEntity } from "./bindings";
  import { errorMessage } from "./errors";
  import {
    addToPolicy,
    choiceText,
    kindLabel,
    lookedUp,
    POLICY_MAX,
    policyCountText,
    suggestionsToShow,
  } from "./gated";

  let { policy = $bindable() }: { policy: PolicyEntity[] } = $props();

  let suggestions = $state.raw<PolicyEntity[]>([]);
  let text = $state("");
  let busy = $state(false);
  let problem = $state<string | null>(null);
  /** The last name's matches, when it had several. */
  let choices = $state.raw<PolicyEntity[]>([]);

  const offered = $derived(suggestionsToShow(suggestions, policy));
  const full = $derived(policy.length >= POLICY_MAX);

  onMount(() => {
    let stopped = false;
    // Without ESI there is nothing to suggest; the name field still works
    // once it is back.
    commands
      .policySuggestions()
      .then((s) => !stopped && (suggestions = s))
      .catch(() => {});
    return () => (stopped = true);
  });

  async function lookUp(event: Event) {
    event.preventDefault();
    const name = text.trim();
    if (name === "" || busy) return;
    busy = true;
    problem = null;
    choices = [];
    try {
      const found = lookedUp(policy, await commands.resolvePolicyName(name));
      policy = found.policy;
      choices = found.choices;
      text = "";
    } catch (e) {
      problem = errorMessage(e);
    } finally {
      busy = false;
    }
  }

  function choose(entity: PolicyEntity) {
    policy = addToPolicy(policy, [entity]);
    choices = [];
  }

  function remove(entity: PolicyEntity) {
    policy = policy.filter((e) => !(e.id === entity.id && e.kind === entity.kind));
  }
</script>

<div class="picker">
  {#if policy.length > 0}
    <ul class="chips" aria-label="Allowed corps and alliances">
      {#each policy as e (`${e.kind}:${e.id}`)}
        <li class:alliance={e.kind === "Alliance"}>
          <span class="kind">{kindLabel(e.kind)}</span>
          {e.name}
          <button type="button" aria-label="Remove {e.name}" onclick={() => remove(e)}>×</button>
        </li>
      {/each}
    </ul>
  {/if}

  {#if offered.length > 0}
    <div class="suggest">
      <span>Your characters':</span>
      {#each offered as e (`${e.kind}:${e.id}`)}
        <button type="button" onclick={() => (policy = addToPolicy(policy, [e]))}>
          + {e.name}
        </button>
      {/each}
    </div>
  {/if}

  <div class="lookup">
    <input
      bind:value={text}
      placeholder="Exact corp or alliance name"
      aria-label="Exact corp or alliance name"
      disabled={full}
      onkeydown={(e) => e.key === "Enter" && lookUp(e)}
    />
    <button type="button" onclick={lookUp} disabled={busy || text.trim() === "" || full}>
      {busy ? "Looking up…" : "Add"}
    </button>
  </div>
  {#if choices.length > 0}
    <div class="suggest" role="group" aria-label="Which one?">
      <span>Which one?</span>
      {#each choices as e (`${e.kind}:${e.id}`)}
        <button type="button" disabled={full} onclick={() => choose(e)}>
          + {choiceText(e)}
        </button>
      {/each}
    </div>
  {/if}
  <p class="count" class:error={problem !== null} role={problem ? "alert" : undefined}>
    {problem ?? policyCountText(policy.length)}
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
