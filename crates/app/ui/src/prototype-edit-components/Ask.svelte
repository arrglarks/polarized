<script lang="ts">
  // PROTOTYPE (#299): the follow-up question. An inline confirmation is one
  // kind. Modeless, one open at a time, Cancel first and focused, Esc
  // cancels, no default button. Optional chips are an action argument: the
  // one confirm button acts on the chosen chip.
  import { onMount } from "svelte";

  let {
    message,
    detail = "",
    chips = [],
    chosen = $bindable(0),
    actions,
    onCancel,
  }: {
    message: string;
    detail?: string;
    chips?: string[];
    chosen?: number;
    actions: { label: string; danger?: boolean; run: () => void }[];
    onCancel: () => void;
  } = $props();

  let cancelBtn = $state<HTMLButtonElement>();
  onMount(() => cancelBtn?.focus());

  function onkeydown(e: KeyboardEvent) {
    if (e.key === "Escape") {
      e.stopPropagation();
      e.preventDefault();
      onCancel();
    }
  }
</script>

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<div class="ask" role="group" aria-label="Question" {onkeydown}>
  <p class="msg" aria-live="polite">{message}</p>
  {#if detail}<p class="detail">{detail}</p>{/if}
  {#if chips.length}
    <div class="chips" role="radiogroup" aria-label="What to remove">
      {#each chips as c, i (c)}
        <button
          type="button"
          class="chip"
          role="radio"
          aria-checked={chosen === i}
          onclick={() => (chosen = i)}>{c}</button
        >
      {/each}
    </div>
  {/if}
  <div class="row">
    <button type="button" bind:this={cancelBtn} onclick={onCancel}>Cancel</button>
    {#each actions as a (a.label)}
      <button type="button" class:danger={a.danger} onclick={a.run}>{a.label}</button>
    {/each}
  </div>
</div>
