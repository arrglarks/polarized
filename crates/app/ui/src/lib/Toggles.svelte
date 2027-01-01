<!--
  A choice as a strip of toggles (spec #585 W24, ADR 0016 rule 31), at most
  one on. Pressing one picks it; pressing the one that is on clears it. It
  shows the pushed value alone, so a refused press changes nothing (rule 9).
  Its look is in `app.css`.
-->
<script lang="ts" generics="T extends string">
  import type { Snippet } from "svelte";

  let {
    label,
    options,
    value,
    inferred = false,
    disabled = false,
    describedBy,
    badNews = false,
    colourOf,
    onPick,
    children,
  }: {
    /** What the strip is for: its name, as nothing in it says so. */
    label: string;
    /** Each choice with its short text, and its full name for assistive
     * technology and the tooltip if the text doesn't say enough. */
    options: readonly { value: T; text: string; name?: string }[];
    /** The one that is on, if any. */
    value: T | null;
    /** `value` is only inferred: marked so, and not on, so pressing it sets
     * it. */
    inferred?: boolean;
    /** Something else gives the value. */
    disabled?: boolean;
    /** The id of what says why it is disabled. */
    describedBy?: string;
    /** The one that is on is bad news. */
    badNews?: boolean;
    /** The CSS colour that fills a choice while it is on, in place of the
     * accent's tint: a class's. */
    colourOf?: (value: T) => string;
    /** Writes the choice, or `null` to clear it. */
    onPick: (value: T | null) => void;
    /** A button that ends the strip and isn't a choice. */
    children?: Snippet;
  } = $props();

  /** WebKit on macOS doesn't focus a clicked button, and a layer hears Esc
   * only while focus is in it (rule 16). */
  function press(event: MouseEvent & { currentTarget: HTMLElement }, option: T, on: boolean) {
    event.currentTarget.focus();
    onPick(on ? null : option);
  }
</script>

<span class="toggles" class:bad-news={badNews} role="group" aria-label={label} aria-describedby={describedBy}>
  {#each options as o (o.value)}
    {@const on = o.value === value && !inferred}
    <button
      type="button"
      aria-label={o.name}
      title={o.name}
      aria-pressed={on}
      class:inferred={o.value === value && inferred}
      class:coloured={colourOf !== undefined}
      style:--colour={colourOf?.(o.value)}
      {disabled}
      onclick={(e) => press(e, o.value, on)}>{o.text}</button
    >
  {/each}
  {@render children?.()}
</span>

<style>
  .toggles > .coloured[aria-pressed="true"] {
    background: var(--colour);
    color: var(--class-text);
  }

  /* An inferred value: italic with a dotted underline (#258). */
  .inferred {
    font-style: italic;
    text-decoration: underline dotted;
    text-underline-offset: 2px;
  }
</style>
