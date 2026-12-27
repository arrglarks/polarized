<script lang="ts">
  // The signature claimed at one end of a connection. Picking one claims it
  // at once, and "none" un-claims the one there. A refused pick goes back to
  // the claimed one (ADR 0016 rule 9).
  import { changeAtOnce } from "./atOnce";
  import type { WormholeLine } from "./bindings";

  let {
    label,
    wormhole,
    onClaim,
    onError,
  }: {
    label: string;
    /** That end's wormhole, with the signatures it can claim. */
    wormhole: WormholeLine;
    /** Claims the signature, or with `null` un-claims the one there. */
    onClaim: (sigId: string | null) => Promise<unknown>;
    /** Shows a refused pick in the notices. */
    onError: (e: unknown) => void;
  } = $props();

  function claim(select: HTMLSelectElement) {
    const sigId = select.value || null;
    changeAtOnce(select, () => wormhole.sig_id ?? "", () => onClaim(sigId), onError);
  }
</script>

<select aria-label={label} value={wormhole.sig_id ?? ""} onchange={(e) => claim(e.currentTarget)}>
  <option value="">none</option>
  {#if wormhole.sig_id}
    <option value={wormhole.sig_id}>{wormhole.sig_id}</option>
  {/if}
  {#each wormhole.claimable as sig (sig)}
    <option value={sig}>{sig}</option>
  {/each}
</select>

<style>
  select {
    padding: 0.3rem 0.5rem;
    border: 1px solid var(--border);
    border-radius: 6px;
    background: var(--bg);
  }
</style>
