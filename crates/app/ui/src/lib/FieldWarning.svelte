<script lang="ts">
  // A warning under a field (#261), in the danger colour: no hole type
  // fits, or a hand-set value is overridden, with "Clear <value>" to clear
  // it. A warning never blocks an edit.
  let {
    text,
    clear = null,
    onClear,
  }: {
    text: string;
    /** The hand-set value the Clear button names, if it has one. */
    clear?: string | null;
    onClear?: () => void;
  } = $props();
</script>

<p class="warn" role="alert">
  ⚠ {text}
  {#if clear !== null}
    <button type="button" class="link" onclick={() => onClear?.()}>Clear {clear}</button>
  {/if}
</p>

<style>
  .warn {
    margin: 0;
    color: var(--danger);
    font-size: 0.85rem;
  }

  .link {
    border: none;
    padding: 0;
    background: none;
    font: inherit;
    color: var(--accent);
    text-decoration: underline;
    cursor: pointer;
  }
</style>
