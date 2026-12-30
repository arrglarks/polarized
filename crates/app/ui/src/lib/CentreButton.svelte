<script lang="ts">
  // The map controls' "centre on my character" button (#271): pans so the
  // followed character's card is in the middle, at the current zoom. The view
  // goes to a character only on a click, and that changes nothing else: not
  // the selected system, nor a hand pick. Rendered inside the flow's
  // <Controls>, so it also centres on a card for a control outside the flow
  // (`centreOn`).
  import { ControlButton, useSvelteFlow } from "@xyflow/svelte";
  import type { CentreTarget } from "./follow";

  let { target }: { target: CentreTarget } = $props();

  const flow = useSvelteFlow();

  /** How long the pan takes, in ms: brief, so it reads as a move. */
  const PAN_MS = 300;

  function centre() {
    if (target.node !== null) centreOn(target.node);
  }

  /** Pans so that the card with node ID `node`, one on the canvas, is in
   * the middle. */
  export function centreOn(node: string) {
    const bounds = flow.getNodesBounds([node]);
    void flow.setCenter(bounds.x + bounds.width / 2, bounds.y + bounds.height / 2, {
      zoom: flow.getZoom(),
      duration: PAN_MS,
    });
  }
</script>

<!-- Off by aria-disabled, not disabled: Svelte Flow turns pointer events
     off on a disabled control, which would hide the tooltip saying why. -->
<ControlButton
  class="centre-on-character"
  onclick={centre}
  title={target.title}
  aria-label={target.title}
  aria-disabled={target.node === null}
>
  <svg viewBox="0 0 24 24" aria-hidden="true">
    <circle cx="12" cy="12" r="6" fill="none" stroke="currentColor" stroke-width="2" />
    <circle cx="12" cy="12" r="2" />
    <path d="M12 1v5M12 18v5M1 12h5M18 12h5" stroke="currentColor" stroke-width="2" />
  </svg>
</ControlButton>

<style>
  :global(.svelte-flow__controls-button.centre-on-character[aria-disabled="true"]) {
    cursor: default;
  }

  :global(.svelte-flow__controls-button.centre-on-character[aria-disabled="true"] svg) {
    opacity: 0.4;
  }
</style>
