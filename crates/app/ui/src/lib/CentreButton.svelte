<script lang="ts">
  // The map controls' "centre on my character" button (#271), which also
  // switches auto-centre on and off (#730). `follow.ts` says what it does when.
  // Rendered inside the flow's <Controls>, so it also pans the flow for
  // `centring.svelte.ts` (`pan`).
  import { ControlButton, useSvelteFlow, type Viewport } from "@xyflow/svelte";
  import type { CentreButtonState } from "./follow";

  let { button, onclick }: { button: CentreButtonState; onclick: (event: MouseEvent) => void } = $props();

  const flow = useSvelteFlow();

  /** Pans to `to`, as `CentredView.pan` says. */
  export function pan(to: Viewport, { ms, level }: { ms: number; level: boolean }): Promise<boolean> {
    // Svelte Flow's smooth way zooms out a little on a long pan.
    return flow.setViewport(to, { duration: ms, interpolate: level ? "linear" : "smooth" });
  }
</script>

<!-- Off by aria-disabled, not disabled: Svelte Flow turns pointer events
     off on a disabled control, which would hide the tooltip saying why. -->
<ControlButton
  class="centre-on-character"
  {onclick}
  title={button.title}
  aria-label={button.title}
  aria-disabled={button.click === null}
  aria-pressed={button.pressed}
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
