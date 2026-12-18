<script lang="ts">
  // The fix on a conflicted signature's row (spec #316 §16.6): "Which
  // hole" and Keep, an action with its argument. Keep on a conflict that
  // isn't founding un-claims the others at once, with an undo; on a
  // founding one its cascade removal question takes Keep's place.
  import ActionWithArgument from "./ActionWithArgument.svelte";
  import { commands, type MapId, type SignatureLine } from "./bindings";
  import { claimantName, conflictText, keepArgument, NEITHER } from "./conflict";
  import RemovalQuestion from "./RemovalQuestion.svelte";

  let {
    mapId,
    system,
    sig,
  }: {
    mapId: MapId;
    /** The system the signature is in. */
    system: number;
    sig: SignatureLine;
  } = $props();

  const keep = keepArgument(
    () => sig.conflict,
    (connection) => commands.resolveConflict(mapId, system, sig.sig_id, connection),
  );
</script>

<div class="conflict">
  <p role="alert">⚠ {conflictText(sig.conflict)}</p>
  <ActionWithArgument label="Which hole" verb="Keep" arg={keep}>
    {#snippet control({ failed, errorId })}
      <select
        aria-label="Which hole {sig.sig_id} is"
        bind:value={keep.value}
        aria-invalid={failed}
        aria-describedby={failed ? errorId : undefined}
      >
        <option value={null} disabled>Choose…</option>
        {#each sig.conflict as c (c.connection_id)}
          <option value={c.connection_id}>{claimantName(c)}</option>
        {/each}
        <option value={NEITHER}>Neither (unknown)</option>
      </select>
    {/snippet}
    {#snippet action(button)}
      <RemovalQuestion trigger={{ kind: "Conflict", system, sig_id: sig.sig_id }}>
        {#snippet control()}{@render button()}{/snippet}
      </RemovalQuestion>
    {/snippet}
  </ActionWithArgument>
</div>

<style>
  /* A sig claimed for more than one connection (spec #100 §9). */
  .conflict {
    display: grid;
    gap: 0.3rem;
    margin: 0.2rem 0 0;
  }

  .conflict p {
    margin: 0;
    color: var(--danger);
  }
</style>
