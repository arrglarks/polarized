<!--
  The wormhole on one side of an opened row (spec #585 W15, W21, W23): its
  signature, its hole type, and on this side the hole types it can still be
  and what its type says. The warnings about it sit under them, on the side
  they are about.
-->
<script lang="ts">
  import type { MapId, UnknownSystem, WormholeLine } from "./bindings";
  import type { Claim } from "./connectionClaims.svelte";
  import HoleTypeField from "./HoleTypeField.svelte";
  import SignatureSelect from "./SignatureSelect.svelte";
  import type { SideEdits } from "./wormholeEdits";
  import WormholeNotes from "./WormholeNotes.svelte";

  let {
    mapId,
    side,
    wormhole,
    edits,
    systemName = "",
    run,
    onClaim,
    onSelectSystem,
    onError,
    editing = $bindable(false),
  }: {
    mapId: MapId;
    /** Which side of the row's wormhole it is. */
    side: "this side" | "the far side";
    /** A connection's wormhole on this side, or an unknown system's. */
    wormhole: WormholeLine | UnknownSystem;
    edits: SideEdits;
    /** The name of the system it is in, for a claim that conflicts there. */
    systemName?: string;
    /** Runs an edit, reporting a refused one. */
    run: (edit: () => Promise<unknown>) => Promise<boolean>;
    /** Sends a claim, or with none un-claims the signature: the row stays
     * open through it. */
    onClaim: (claim: Claim) => Promise<unknown>;
    /** Selects a system, showing its panel. */
    onSelectSystem: (system: number) => void;
    /** Shows a refused at-once change in the notices. */
    onError: (e: unknown) => void;
    /** Whether its hole type is being edited, so the panel's swap waits. */
    editing?: boolean;
  } = $props();

  /** The wormhole as a connection's: only that claims a signature. */
  const end = $derived("claimable" in wormhole ? wormhole : null);
  const { clearClass } = $derived(edits);

  // The hole type field, so a possible type can replace what is typed in it.
  let holeType = $state<HoleTypeField>();
</script>

<div class="side">
  <div class="hole">
    {#if end && edits.claim}
      {@const { claim } = edits}
      <SignatureSelect
        label="Signature on {side}"
        wormhole={end}
        onClaim={(sigId) => onClaim(claim(sigId))}
        {onError}
      />
    {:else}
      <code>{wormhole.sig_id}</code>
    {/if}
    <!-- An inferred type (#259) is the placeholder: typing overrides it. -->
    <div class="type">
      <HoleTypeField
        label="Hole type on {side}"
        labelHidden
        {mapId}
        end={edits.end}
        value={wormhole.hole_type}
        placeholder={wormhole.inferred_hole_type ?? "Hole type"}
        onCommit={(code) => edits.setHoleType(code)}
        bind:editing
        bind:this={holeType}
      />
    </div>
  </div>
  <!-- On this side the row says itself how to fix a conflicting claim, unless
       the signature has gone from the system: then there is no row for it. -->
  <WormholeNotes
    {wormhole}
    types={side === "this side"
      ? {
          label: "Possible hole types on this side",
          onPick: (code) => holeType?.replace(code),
        }
      : null}
    onClearClass={clearClass && (() => run(clearClass))}
    fix={side === "the far side" && end
      ? { systemName, onFollow: () => onSelectSystem(end.system) }
      : null}
  />
</div>

<style>
  .side {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: 0.3rem;
  }

  .hole {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.2rem 0.4rem;
  }

  .hole > :global(select) {
    padding-block: 0.1rem;
  }

  .type {
    flex: 0 1 6.5rem;
    min-width: 4rem;
  }
</style>
