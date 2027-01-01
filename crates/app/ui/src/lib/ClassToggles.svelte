<!--
  The class an unknown system has, as toggles as wide as the panel. C1 to C6
  and high, low and null-sec are always in reach; "…" shows the others. One of
  those that counts shows without it.
-->
<script lang="ts">
  import { classChoices } from "./classChoices";
  import { classColour } from "./classColour";
  import Toggles from "./Toggles.svelte";

  let {
    classes,
    value,
    inferred,
    given,
    describedBy,
    onPick,
  }: {
    /** The classes that can be set by hand, from the view (`MapView.classes`). */
    classes: string[];
    value: string | null;
    /** `value` is only inferred. */
    inferred: boolean;
    /** Its hole type gives the class. */
    given: boolean;
    /** The id of what says so. */
    describedBy?: string;
    /** Writes the class, or `null` to clear it. */
    onPick: (value: string | null) => void;
  } = $props();

  const choices = $derived(classChoices(classes));
  /** "…" was pressed: every other class shows. */
  let all = $state(false);
  const others = $derived(all && !given ? choices.other : choices.other.filter((cls) => cls === value));
  const named = (list: string[]) => list.map((cls) => ({ value: cls, text: cls }));

  /** WebKit on macOS doesn't focus a clicked button (rule 16). */
  function toggleAll(event: MouseEvent & { currentTarget: HTMLElement }) {
    event.currentTarget.focus();
    all = !all;
  }
</script>

<div class="classes">
  <Toggles
    label="Class"
    options={named(choices.common)}
    {value}
    {inferred}
    disabled={given}
    {describedBy}
    colourOf={classColour}
    {onPick}
  >
    <button
      type="button"
      aria-label="Other classes"
      title="Other classes"
      aria-expanded={all && !given}
      disabled={given}
      onclick={toggleAll}>…</button
    >
  </Toggles>
  {#if others.length > 0}
    <Toggles
      label="Other classes"
      options={named(others)}
      {value}
      {inferred}
      disabled={given}
      {describedBy}
      colourOf={classColour}
      {onPick}
    />
  {/if}
</div>

<style>
  .classes {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: 0.3rem;
  }

  /* The gaps are the lines between the buttons, also where they wrap. */
  .classes > :global(.toggles) {
    display: flex;
    flex-wrap: wrap;
    gap: 1px;
    background: var(--border);
  }

  .classes > :global(.toggles:first-child) {
    display: grid;
    grid-template-columns: repeat(10, minmax(0, 1fr));
  }

  .classes > :global(.toggles > button) {
    flex: 1 1 auto;
    padding: 0.25rem 0;
    border: none;
  }

  /* Without room for ten in a line, they take two. Then the corners aren't
     those of the first and the last. */
  @container (max-width: 18rem) {
    .classes > :global(.toggles:first-child) {
      grid-template-columns: repeat(5, minmax(0, 1fr));
    }

    .classes > :global(.toggles:not(:first-child) > button) {
      padding-inline: 0.35rem;
    }

    .classes > :global(.toggles),
    .classes > :global(.toggles > button) {
      border-radius: 0;
    }
  }
</style>
