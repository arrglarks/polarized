<script lang="ts">
  // One setting that is a number, in the Settings panel: its value between
  // − and +.
  let {
    label,
    text,
    atMin,
    atMax,
    step,
    more = $bindable(),
  }: {
    label: string;
    /** The value, in words. */
    text: string;
    atMin: boolean;
    atMax: boolean;
    /** − or + pressed, also at the end of the range. */
    step: (by: 1 | -1) => void;
    /** The + button. */
    more?: HTMLButtonElement;
  } = $props();

  /** The button keeps focus, which a click doesn't give it in WebKit on
   * macOS, so Esc still closes the panel. */
  function press(event: MouseEvent & { currentTarget: HTMLButtonElement }, by: 1 | -1) {
    event.currentTarget.focus();
    step(by);
  }
</script>

<div class="setting" role="group" aria-label={label}>
  <span>{label}</span>
  <!-- aria-disabled, not disabled, at the ends of the range: the press that
       gets there keeps focus on its button. -->
  <div class="stepper">
    <button
      aria-label="Decrease {label.toLowerCase()}"
      aria-disabled={atMin}
      onclick={(e) => press(e, -1)}>−</button
    >
    <output aria-live="polite">{text}</output>
    <button
      bind:this={more}
      aria-label="Increase {label.toLowerCase()}"
      aria-disabled={atMax}
      onclick={(e) => press(e, 1)}>+</button
    >
  </div>
</div>

<style>
  .setting {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 0.3rem 0.6rem;
  }

  .stepper {
    display: flex;
    align-items: center;
    gap: 0.4rem;
  }

  button {
    padding: 0.15rem 0.6rem;
  }

  button[aria-disabled="true"] {
    opacity: 0.5;
    cursor: default;
  }

  /* As wide as "Own system", so − and + stay put. */
  output {
    min-width: 5.5rem;
    text-align: center;
    font-variant-numeric: tabular-nums;
  }
</style>
