<script lang="ts" generics="T extends string">
  // One setting with a few options in the Settings panel (#447), as chips
  // (ADR 0016 rule 31). A pick applies at once.
  import type { ChoiceSetting } from "./choice.svelte";

  let {
    choice,
    note = null,
  }: {
    /** A `Choice` of the UI's own, or one that Rust keeps. */
    choice: {
      readonly setting: Pick<ChoiceSetting<T>, "label" | "options">;
      readonly value: T;
      pick(value: T): void;
    };
    /** A line under the chips. */
    note?: string | null;
  } = $props();

  const noteId = $props.id();

  /** A chip pressed. It keeps focus, which a click doesn't give a button in
   * WebKit on macOS, so Esc still closes the panel. */
  function pick(event: MouseEvent & { currentTarget: HTMLButtonElement }, value: T) {
    event.currentTarget.focus();
    choice.pick(value);
  }
</script>

<div class="setting">
  <span>{choice.setting.label}</span>
  <div class="chips" role="radiogroup" aria-label={choice.setting.label} aria-describedby={note ? noteId : undefined}>
    {#each choice.setting.options as option (option.value)}
      <button
        type="button"
        class="chip"
        role="radio"
        aria-checked={option.value === choice.value}
        onclick={(e) => pick(e, option.value)}>{option.label}</button
      >
    {/each}
  </div>
  {#if note}
    <small id={noteId}>{note}</small>
  {/if}
</div>

<style>
  .setting {
    display: grid;
    gap: 0.3rem;
  }

  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: 0.3rem;
  }

  small {
    color: var(--muted);
  }
</style>
