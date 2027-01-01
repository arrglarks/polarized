<script lang="ts">
  // Settings' group "Appearance": text size (#265) and the theme (#574).
  import SettingSelect from "./SettingSelect.svelte";
  import SettingStepper from "./SettingStepper.svelte";
  import {
    applyTextSize,
    DEFAULT_TEXT_SIZE,
    MAX_TEXT_SIZE,
    MIN_TEXT_SIZE,
    saveTextSize,
    stepTextSize,
  } from "./textSize";
  import { theme } from "./theme";

  let {
    textSize = $bindable(),
  }: {
    /** In percent. */
    textSize: number;
  } = $props();

  let larger = $state<HTMLButtonElement>();

  function setSize(next: number) {
    if (next === textSize) return;
    textSize = next;
    applyTextSize(next);
    saveTextSize(next);
  }

  /** Back to 100%. The button goes with it, so focus moves on first (rule 21). */
  function reset() {
    larger?.focus();
    setSize(DEFAULT_TEXT_SIZE);
  }
</script>

<SettingStepper
  label="Text size"
  text="{textSize}%"
  atMin={textSize === MIN_TEXT_SIZE}
  atMax={textSize === MAX_TEXT_SIZE}
  step={(by) => setSize(stepTextSize(textSize, by))}
  bind:more={larger}
/>
{#if textSize !== DEFAULT_TEXT_SIZE}
  <button class="reset" onclick={reset}>Reset to {DEFAULT_TEXT_SIZE}%</button>
{/if}
<SettingSelect choice={theme} />

<style>
  .reset {
    justify-self: end;
  }
</style>
