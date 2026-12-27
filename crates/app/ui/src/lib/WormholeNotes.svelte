<!--
  What one end of a wormhole line has to say under its signature and hole
  type, in the Connection panel and in a wormhole's opened row: the hole
  types it can still be, the warnings about it, and what its type says. A
  warning (#261) never blocks an edit.
-->
<script lang="ts">
  import type { UnknownSystem, WormholeLine } from "./bindings";
  import { claimedTooText } from "./conflict";
  import FieldWarning from "./FieldWarning.svelte";
  import HoleTypeFacts from "./HoleTypeFacts.svelte";
  import PossibleTypes from "./PossibleTypes.svelte";
  import { NO_TYPE_FITS, overriddenText } from "./wormhole";

  let {
    wormhole,
    types,
    onClearClass,
    fix,
  }: {
    /** A connection's wormhole at this end, or an unknown system's. */
    wormhole: WormholeLine | UnknownSystem;
    /** Its possible hole types, by their accessible name and what a pick
     * does, and its type's facts; `null` to leave both out. */
    types: { label: string; onPick: (code: string) => void } | null;
    /** Clears the class set by hand on its signature; `null` without one. */
    onClearClass: (() => void) | null;
    /** The way to a conflicting claim's fix, on its signature's row in the
     * system named; `null` where that is the row it is in. */
    fix: { systemName: string; onFollow: () => void } | null;
  } = $props();

  /** The wormhole as a connection's: only that claims a signature, and has
   * its hole type's facts. */
  const end = $derived("claimable" in wormhole ? wormhole : null);
</script>

<!-- A pick is the ordinary hole type edit, on this end alone, and replaces
     any typed text (rule 8). -->
{#if types}
  <PossibleTypes
    possible={wormhole.possible_hole_types ?? []}
    label={types.label}
    onPick={types.onPick}
  />
{/if}
{#if wormhole.no_type_fits}
  <FieldWarning text={NO_TYPE_FITS} />
{/if}
{#if end && end.overridden_class !== null && onClearClass}
  <FieldWarning
    text={overriddenText("Class", end.overridden_class, end.class)}
    clear={end.overridden_class}
    onClear={onClearClass}
  />
{/if}
{#if end?.conflict && end.sig_id !== null}
  <p class="conflict" role="alert">
    ⚠ {claimedTooText(end.sig_id)}
    {#if fix}
      <button type="button" class="link" onclick={fix.onFollow}>
        Fix it on its row in {fix.systemName}
      </button>
    {/if}
  </p>
{/if}
{#if types && end?.details}
  <HoleTypeFacts details={end.details} />
{/if}

<style>
  /* Its signature is claimed by another connection too (spec #100 §9). */
  .conflict {
    margin: 0;
    color: var(--danger);
    font-size: 0.85rem;
  }
</style>
