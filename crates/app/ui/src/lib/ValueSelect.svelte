<script lang="ts" generics="T extends string">
  // A class or size select (#258, #259). While something gives the value,
  // that one counts: shown, and not set here. An inferred value is the
  // default option, in italic, so choosing any value overrides it; the
  // "not known" default clears a value set by hand. It applies at once, and
  // a refused pick goes back to the pushed value (rule 9).
  import { changeAtOnce } from "./atOnce";
  import { valueSelect } from "./valueSelect";

  let {
    label,
    labelHidden = false,
    describedBy,
    value,
    inferred,
    given,
    options,
    onChange,
    onError,
  }: {
    label: string;
    /** The label is only the select's name: something beside it shows it. */
    labelHidden?: boolean;
    /** The id of what says why it is disabled, if something does. */
    describedBy?: string;
    value: T | null;
    inferred: boolean;
    /** Given by a hole type or the far system: the select is disabled. */
    given: boolean;
    /** The values that can be set by hand, from the view. */
    options: T[];
    /** Writes the value picked, or `null` for the default option. */
    onChange: (value: T | null) => Promise<unknown>;
    /** Shows a refused pick in the notices. */
    onError: (e: unknown) => void;
  } = $props();

  const pick = $derived(valueSelect(value, inferred));

  function change(select: HTMLSelectElement) {
    const chosen = (select.value || null) as T | null;
    changeAtOnce(select, () => pick.value, () => onChange(chosen), onError);
  }
</script>

<label>
  {#if !labelHidden}{label}{/if}
  <select
    aria-label={label}
    aria-describedby={describedBy}
    value={pick.value}
    disabled={given}
    class:inferred={pick.inferredDefault}
    onchange={(e) => change(e.currentTarget)}
  >
    <option value="" class:inferred={pick.inferredDefault}>{pick.defaultLabel}</option>
    {#each options as o (o)}
      <option value={o}>{o}</option>
    {/each}
  </select>
</label>

<style>
  label {
    display: grid;
    gap: 0.2rem;
    font-size: 0.85rem;
  }

  select {
    padding: 0.3rem 0.5rem;
    border: 1px solid var(--border);
    border-radius: 6px;
    background: var(--bg);
    font: inherit;
  }

  select.inferred,
  option.inferred {
    font-style: italic;
  }

  /* Only the inferred default is italic, not the values to pick. */
  select.inferred option:not(.inferred) {
    font-style: normal;
  }
</style>
