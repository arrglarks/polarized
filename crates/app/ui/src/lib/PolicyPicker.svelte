<script lang="ts">
  // Choosing a gated map's corps and alliances. Public ESI has no name
  // search, so a name must be exact (as EVE matches it: any case, or a
  // ticker); your own characters' corps and alliances are offered first.
  // A name that matches several is offered as a choice.
  //
  // The name box and Add are an action with its argument (spec #316 §9):
  // Enter in the box presses Add, Esc clears it, and Esc in an empty box
  // closes the dialog.
  import { onMount, tick } from "svelte";
  import { ActionArgument } from "./actionArgument.svelte";
  import ActionWithArgument from "./ActionWithArgument.svelte";
  import { commands, POLICY_MAX, type PolicyEntity } from "./bindings";
  import { FocusFallback, type Focusable } from "./focusFallback";
  import { addToPolicy, kindLabel, lookedUp, policyCountText, suggestionsToShow } from "./gated";

  let { policy = $bindable() }: { policy: PolicyEntity[] } = $props();

  let suggestions = $state.raw<PolicyEntity[]>([]);
  /** The last name's matches, when it had several. */
  let choices = $state.raw<PolicyEntity[]>([]);
  let nameBox = $state<HTMLInputElement>();

  const offered = $derived(suggestionsToShow(suggestions, policy));
  const full = $derived(policy.length >= POLICY_MAX);
  const fallback = new FocusFallback();

  const lookup = new ActionArgument<string>({
    empty: "",
    isEmpty: (name) => name.trim() === "",
    action: async (name) => {
      choices = [];
      const found = lookedUp(policy, await commands.resolvePolicyName(name.trim()));
      policy = found.policy;
      choices = found.choices;
    },
  });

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

  const key = (e: PolicyEntity) => `${e.kind}:${e.id}`;

  /**
   * Changes the policy from a control in a list that may then leave. Focus
   * goes to the next item, the previous one, or else the name box (rule 21).
   */
  async function fromList(event: Event, change: () => void) {
    const origin = event.currentTarget as HTMLElement;
    const item = origin.closest("li") ?? origin;
    const control = (el: Element | null) => (el?.matches("button") ? el : el?.querySelector("button")) as Focusable | null;
    fallback.leaving(origin, {
      next: control(item.nextElementSibling),
      previous: control(item.previousElementSibling),
      container: nameBox,
    });
    change();
    await tick();
    fallback.settle();
  }

  function add(event: Event, entity: PolicyEntity) {
    void fromList(event, () => {
      policy = addToPolicy(policy, [entity]);
      choices = [];
    });
  }

  function remove(event: Event, entity: PolicyEntity) {
    void fromList(event, () => {
      policy = policy.filter((e) => key(e) !== key(entity));
    });
  }
</script>

<div class="picker">
  {#if policy.length > 0}
    <ul class="entries" aria-label="Allowed corps and alliances">
      {#each policy as e (key(e))}
        <li class:alliance={e.kind === "Alliance"}>
          <span class="kind">{kindLabel(e.kind)}</span>
          {e.name}
          <button type="button" class="icon" aria-label="Remove {e.name}" onclick={(ev) => remove(ev, e)}>×</button>
        </li>
      {/each}
    </ul>
  {/if}

  {#if offered.length > 0}
    <div class="offer">
      <p id="policy-suggested">Add one of your characters':</p>
      <div class="options" role="listbox" aria-labelledby="policy-suggested">
        {#each offered as e (key(e))}
          <button type="button" class="option" role="option" aria-selected="false" onclick={(ev) => add(ev, e)}>
            <span class="kind">{kindLabel(e.kind)}</span>
            {e.name}
          </button>
        {/each}
      </div>
    </div>
  {/if}

  <ActionWithArgument label="Add a corp or alliance" verb="Add" busyVerb="Looking up…" arg={lookup} disabled={full}>
    {#snippet control({ failed, errorId })}
      <input
        bind:this={nameBox}
        bind:value={lookup.value}
        onkeydown={(e) => lookup.keydown(e)}
        placeholder="Exact corp or alliance name"
        aria-label="Exact corp or alliance name"
        aria-invalid={failed}
        aria-describedby={failed ? errorId : undefined}
        disabled={full}
      />
    {/snippet}
    {#snippet current()}
      <span class="count">{policyCountText(policy.length)}</span>
    {/snippet}
  </ActionWithArgument>

  {#if choices.length > 0}
    <div class="offer">
      <p id="policy-which">Add which one?</p>
      <div class="options" role="listbox" aria-labelledby="policy-which">
        {#each choices as e (key(e))}
          <button
            type="button"
            class="option"
            role="option"
            aria-selected="false"
            disabled={full}
            onclick={(ev) => add(ev, e)}
          >
            <span class="kind">{kindLabel(e.kind)}</span>
            {e.name}
          </button>
        {/each}
      </div>
    </div>
  {/if}
</div>

<style>
  .picker {
    display: grid;
    gap: 0.5rem;
  }

  .entries {
    display: flex;
    flex-wrap: wrap;
    gap: 0.3rem;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .entries li {
    display: flex;
    align-items: center;
    gap: 0.3rem;
    padding: 0.15rem 0.2rem 0.15rem 0.5rem;
    border: 1px solid var(--border);
    border-radius: 999px;
    font-size: 0.85rem;
  }

  .entries li.alliance {
    border-color: var(--accent);
  }

  .entries button {
    padding: 0 0.3rem;
    font-size: inherit;
  }

  .kind {
    display: inline-block;
    min-width: 3.5rem;
    font-size: 0.7rem;
    text-transform: uppercase;
    color: var(--muted);
  }

  .offer {
    display: grid;
    gap: 0.25rem;
    font-size: 0.85rem;
  }

  .offer p {
    margin: 0;
    color: var(--muted);
  }

  input {
    font: inherit;
    padding: 0.3rem 0.5rem;
    border: 1px solid var(--border);
    border-radius: 6px;
    background: var(--bg);
    color: inherit;
  }
</style>
