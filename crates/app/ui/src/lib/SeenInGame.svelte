<script lang="ts">
  // The Seen in game section of the Connection and Unknown panels (spec
  // #316 §18.5, §19.4): the report buttons under a visible "Report" label,
  // and Clear EOL and Clear mass while there is such a report (ADR 0016 rule
  // 32, spec #585 W30). Mass and Collapsed get an undo toast from Rust;
  // Collapsed is danger (rule 26).
  import type { EolStage, MassState } from "./bindings";
  import { keepFocusWhenHidden } from "./leavingControl.svelte";

  let {
    eolReported,
    massReported,
    onEol,
    onClearEol,
    onMass,
    onClearMass,
    onCollapsed,
  }: {
    /** Whether the hole has an EOL report, so Clear EOL shows. */
    eolReported: boolean;
    /** Whether the hole has a mass report, so Clear mass shows. */
    massReported: boolean;
    onEol: (stage: EolStage) => void;
    onClearEol: () => void;
    onMass: (mass: MassState) => void;
    onClearMass: () => void;
    /** Only a connection can be marked collapsed. */
    onCollapsed?: () => void;
  } = $props();

  const id = $props.id();

  let eolReport: HTMLButtonElement | undefined = $state();
  let clearEol: HTMLButtonElement | undefined = $state();
  let massReport: HTMLButtonElement | undefined = $state();
  let clearMass: HTMLButtonElement | undefined = $state();
  // Each Clear goes with the report it clears, so its focus goes to the
  // buttons that make such a report (rule 21).
  keepFocusWhenHidden(
    () => eolReported,
    () => clearEol,
    () => eolReport,
  );
  keepFocusWhenHidden(
    () => massReported,
    () => clearMass,
    () => massReport,
  );
</script>

<section>
  <h3>Seen in game</h3>
  <div class="report" role="group" aria-labelledby="{id}-report">
    <span class="label" id="{id}-report">Report</span>
    <div class="actions">
      <button bind:this={eolReport} onclick={() => onEol("Eol4h")}>EOL 4h</button>
      <button onclick={() => onEol("Eol1h")}>EOL 1h</button>
      <button bind:this={massReport} onclick={() => onMass("Reduced")}>Mass reduced</button>
      <button onclick={() => onMass("Critical")}>Mass critical</button>
      {#if onCollapsed}
        <button class="danger" onclick={onCollapsed}>Collapsed</button>
      {/if}
    </div>
  </div>
  {#if eolReported || massReported}
    <div class="actions clear">
      {#if eolReported}
        <button bind:this={clearEol} onclick={onClearEol}>Clear EOL</button>
      {/if}
      {#if massReported}
        <button bind:this={clearMass} onclick={onClearMass}>Clear mass</button>
      {/if}
    </div>
  {/if}
</section>

<style>
  h3 {
    margin: 0 0 0.3rem;
    font-size: 0.9rem;
  }

  .label {
    display: block;
    margin-bottom: 0.25rem;
    color: var(--muted);
    font-size: 0.75rem;
    text-transform: uppercase;
    letter-spacing: 0.04em;
  }

  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: 0.4rem;
  }

  .clear {
    margin-top: 0.4rem;
  }
</style>
