<script lang="ts" generics="T">
  // An action with its argument (spec #316 §1.6, ADR 0016 rule 4): the
  // argument's control and the action's button, drawn as one unit in a
  // dashed group with a label, with the current value beside them. The
  // argument is never written on its own; `arg` holds it, runs the action
  // and says why it failed.
  import type { Snippet } from "svelte";
  import type { ActionArgument } from "./actionArgument.svelte";

  let {
    label,
    verb,
    busyVerb = verb,
    arg,
    disabled = false,
    control,
    current,
    action,
  }: {
    /** The group's label, as "Add a corp or alliance". */
    label: string;
    /** The button's label, as "Add". */
    verb: string;
    /** Its label while the action runs, as "Looking up…". */
    busyVerb?: string;
    /** The argument and its action. */
    arg: ActionArgument<T>;
    /** Whether the action can't be pressed for a reason beyond the argument. */
    disabled?: boolean;
    /**
     * The argument's control. Bind it to `arg.value`; a text box hands its
     * keys to `arg.keydown`. `errorId` is the error line's id, for
     * `aria-describedby` while `failed`.
     */
    control: Snippet<[{ failed: boolean; errorId: string }]>;
    /** The current value, shown beside the action. */
    current?: Snippet;
    /**
     * The action's button, for a caller that wraps it, as a conflict's
     * Keep in its removal question. Render `button`, the plain button.
     */
    action?: Snippet<[Snippet]>;
  } = $props();

  const id = $props.id();
  const labelId = `${id}-label`;
  const errorId = `${id}-error`;
</script>

{#snippet button()}
  <button type="button" onclick={() => arg.press()} disabled={disabled || arg.busy || arg.empty}>
    {arg.busy ? busyVerb : verb}
  </button>
{/snippet}

<div class="argument" role="group" aria-labelledby={labelId}>
  <span class="label" id={labelId}>{label}</span>
  <div class="row">
    {@render control({ failed: arg.failure !== null, errorId })}
    {#if action}
      {@render action(button)}
    {:else}
      {@render button()}
    {/if}
  </div>
  {#if arg.failure}
    <p class="error" role="alert" id={errorId}>{arg.failure}</p>
  {/if}
  {#if current}
    <div class="current">{@render current()}</div>
  {/if}
</div>

<style>
  .argument {
    display: grid;
    gap: 0.3rem;
    padding: 0.4rem 0.5rem;
    border: 1px dashed var(--border);
    border-radius: 8px;
  }

  .label {
    font-size: 0.7rem;
    text-transform: uppercase;
    color: var(--muted);
  }

  .row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.4rem;
  }

  .row > :global(:first-child) {
    flex: 1;
  }

  .error,
  .current {
    margin: 0;
    font-size: 0.8rem;
    color: var(--muted);
  }

  .error {
    color: var(--danger);
  }
</style>
