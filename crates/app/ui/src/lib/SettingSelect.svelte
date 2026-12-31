<script lang="ts" generics="T extends string">
  // One setting with a few named options in the Settings panel (#447, #766),
  // as a select (ADR 0016 rule 31). A pick applies at once, and a refused one
  // goes back to the last pushed value (rule 9).
  import { changeAtOnce } from "./atOnce";
  import type { ShownSetting } from "./choice.svelte";

  let {
    choice,
    note = null,
    onError = (e) => {
      throw e;
    },
  }: {
    /** A `Choice` of the UI's own, or one that Rust keeps. */
    choice: {
      readonly setting: ShownSetting<T>;
      readonly value: T;
      pick(value: T): void | Promise<unknown>;
    };
    /** A line under the select. */
    note?: string | null;
    /** Shows a refused pick in the notices. A setting that Rust keeps needs
     * it: only Rust refuses any. */
    onError?: (e: unknown) => void;
  } = $props();

  const id = $props.id();

  /** The select keeps focus, which a click doesn't give it in WebKit on
   * macOS, so Esc still closes the panel. */
  function change(select: HTMLSelectElement) {
    select.focus();
    const to = select.value as T;
    void changeAtOnce(select, () => choice.value, async () => choice.pick(to), onError);
  }
</script>

<div class="setting">
  <label for={id}>{choice.setting.label}</label>
  <select
    {id}
    aria-label={choice.setting.name}
    aria-describedby={note ? `${id}-note` : undefined}
    value={choice.value}
    onchange={(e) => change(e.currentTarget)}
  >
    {#each choice.setting.options as option (option.value)}
      <option value={option.value}>{option.label}</option>
    {/each}
  </select>
  {#if note}
    <small id="{id}-note">{note}</small>
  {/if}
</div>

<style>
  /* The select goes below its label when there isn't the width for both. */
  .setting {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.3rem 0.6rem;
  }

  label {
    flex: 1 1 7rem;
  }

  select {
    max-width: 100%;
    padding: 0.2rem 0.4rem;
    border: 1px solid var(--border);
    border-radius: 6px;
    background: var(--surface);
  }

  small {
    flex-basis: 100%;
    color: var(--muted);
  }
</style>
