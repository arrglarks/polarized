<!--
  Where a wormhole leads, in its opened row (spec #585 W15). Once known, its
  class and system, with a "Change" that puts the "Leads to" search in their
  place; until then, the search. Naming, changing and setting it back to
  unknown swap the two, and focus stays in the field through each.
-->
<script lang="ts">
  import { tick } from "svelte";
  import type { MapId, SignatureLine } from "./bindings";
  import ClassTag from "./ClassTag.svelte";
  import { firstOf, focusIfLost, heldControl } from "./focusFallback";
  import LeadsToSearch from "./LeadsToSearch.svelte";
  import { closesPanel } from "./sidePanel";
  import { markHandled } from "./shortcuts";
  import type { WormholeRow } from "./systemWormholes";

  let {
    mapId,
    system,
    sig,
    far,
    run,
  }: {
    mapId: MapId;
    /** The system the row is in. */
    system: number;
    /** The wormhole's signature there; without one, where it leads can't be
     * changed. */
    sig: SignatureLine | null;
    far: WormholeRow["far"];
    /** Runs an edit, showing its error if it fails. */
    run: (edit: () => Promise<unknown>) => Promise<boolean>;
  } = $props();

  /** "Change" was pressed: the search shows, though the system is known. */
  let changing = $state(false);
  /** The signature, while it can be told where it leads. */
  const teller = $derived(sig?.can_lead_to ? sig : null);
  const searching = $derived(teller !== null && (far === null || changing));

  // "Change" goes with the signature: the next one starts afresh.
  $effect(() => {
    if (teller === null) changing = false;
  });

  let place: HTMLElement;
  let changeButton = $state<HTMLButtonElement>();
  /** The field's own control: the search, or "Change". */
  const control = firstOf(
    () => changeButton,
    () => place?.querySelector("input"),
  );

  async function change() {
    changing = true;
    await tick();
    control.focus();
  }

  /** Esc puts the system back in the search's place, the innermost layer
   * after a list or a question in it (rule 16). */
  async function keydown(event: KeyboardEvent) {
    if (!searching || far === null || !closesPanel(event)) return;
    markHandled(event);
    changing = false;
    await tick();
    control.focus();
  }

  // An answer, or a push, swaps the search and the system: focus on what
  // went goes to what came.
  let held: unknown = null;
  $effect.pre(() => {
    void searching;
    held = place ? heldControl(place) : null;
  });
  $effect(() => {
    void searching;
    if (held instanceof Element && !held.isConnected) focusIfLost(control);
    held = null;
  });
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="leads-to" class:named={!searching} bind:this={place} onkeydown={keydown}>
  {#if teller && searching}
    <LeadsToSearch
      {mapId}
      {system}
      sigId={teller.sig_id}
      founding={teller.far_end?.founding ?? false}
      {run}
      onDone={() => (changing = false)}
      fallback={() => control}
    />
  {:else if far}
    <span>
      {#if far.class}<ClassTag cls={far.class} />{/if}
      {far.home ? "⌂ " : ""}{far.name}{far.label ? ` ${far.label}` : ""}
    </span>
    {#if teller}
      <button type="button" class="link" bind:this={changeButton} onclick={change}>Change</button>
    {/if}
  {:else}
    ?
  {/if}
</div>

<style>
  .leads-to {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: 0.3rem;
  }

  .named {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 0.2rem 0.6rem;
  }
</style>
