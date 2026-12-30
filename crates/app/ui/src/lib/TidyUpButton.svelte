<script lang="ts">
  // The map controls' "Tidy up the map" button (#688 D45), which only the web
  // has. Rendered inside the flow's <Controls>.
  import { ControlButton } from "@xyflow/svelte";

  let { off, onclick }: { /** The first picture or a tidy up is being worked out. */ off: boolean; onclick: () => void } = $props();
</script>

<!-- Off by aria-disabled, not disabled, so that it keeps focus (D49). -->
<ControlButton
  class="tidy-up"
  onclick={() => {
    if (!off) onclick();
  }}
  title="Tidy up the map"
  aria-label="Tidy up the map"
  aria-disabled={off}
>
  <!-- A broom. -->
  <svg viewBox="0 0 24 24" aria-hidden="true">
    <path d="M12 1v9" fill="none" stroke="currentColor" stroke-width="2.5" stroke-linecap="round" />
    <path d="M5 10h14v3H5z" />
    <path d="M5 15h14l2 8h-4l-1-4v4h-3v-4h-2v4H8v-4l-1 4H3z" />
  </svg>
</ControlButton>

<style>
  :global(.svelte-flow__controls-button.tidy-up[aria-disabled="true"]) {
    cursor: default;
  }

  :global(.svelte-flow__controls-button.tidy-up[aria-disabled="true"] svg) {
    opacity: 0.4;
  }
</style>
