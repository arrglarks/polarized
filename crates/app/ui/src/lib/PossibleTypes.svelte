<script lang="ts">
  // A wormhole's possible hole types (#257, #259) as chips, statics marked
  // ★: the first few, the rest behind "+N more". A pick is the ordinary
  // hole type edit, exactly as typing it. A click doesn't take focus from
  // the hole type field, so the pick replaces typed text and commits once,
  // instead of the field committing it first on leaving (rule 8).
  import type { PossibleHoleType } from "./bindings";

  let {
    possible,
    label,
    onPick,
  }: {
    possible: PossibleHoleType[];
    /** The chips' accessible name. */
    label: string;
    onPick: (code: string) => void;
  } = $props();

  const SHOWN = 6;
  let expanded = $state(false);
  const chips = $derived(expanded ? possible : possible.slice(0, SHOWN));
</script>

{#if possible.length > 0}
  <div class="chips" aria-label={label}>
    <span class="muted">{possible.length} possible:</span>
    {#each chips as p (p.code)}
      <button
        type="button"
        class="chip"
        class:static={p.is_static}
        title={p.is_static ? `${p.code}, static` : p.code}
        onmousedown={(e) => e.preventDefault()}
        onclick={() => onPick(p.code)}
      >
        {#if p.is_static}★{/if}{p.code}
      </button>
    {/each}
    {#if !expanded && possible.length > SHOWN}
      <button type="button" class="more" onclick={() => (expanded = true)}>
        +{possible.length - SHOWN} more
      </button>
    {/if}
  </div>
{/if}

<style>
  .chips {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 4px;
    font-size: 0.85rem;
  }

  .muted {
    color: var(--muted);
  }

  .chip {
    border: 1px solid var(--border);
    border-radius: 999px;
    padding: 1px 8px;
    background: var(--bg);
    font-family: ui-monospace, monospace;
    font-size: 0.8rem;
    cursor: pointer;
  }

  .chip.static {
    border-color: var(--accent);
    color: var(--accent);
    font-weight: 700;
  }

  .more {
    border: none;
    background: none;
    padding: 0;
    color: var(--accent);
    text-decoration: underline;
    font-size: 0.85rem;
    cursor: pointer;
  }
</style>
