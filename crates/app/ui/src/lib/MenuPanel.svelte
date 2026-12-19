<!--
  The popover of a top bar menu: a labelled region under its toggle, inside
  the window whatever the text size, scrolling when it is taller than the
  room below. Put it in a DisclosureMenu's `children`. It keeps the
  toggle's gap in `menuPlacement.ts` (4px).
-->
<script lang="ts">
  import type { Snippet } from "svelte";
  import { underToggle } from "./menuPlacement";

  let {
    label,
    name,
    width = "26rem",
    children,
  }: {
    /** The region's accessible name. */
    label: string;
    /** Which menu it is, as a class: "map-panel". */
    name: string;
    width?: string;
    children: Snippet;
  } = $props();
</script>

<div class="menu-panel {name}" role="region" aria-label={label} style:width {@attach underToggle}>
  {@render children()}
</div>

<style>
  .menu-panel {
    position: absolute;
    top: calc(100% + 4px);
    z-index: 10;
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    align-content: start;
    gap: 0.5rem;
    max-width: calc(100vw - 16px);
    overflow-y: auto;
    overflow-wrap: anywhere;
    padding: 0.75rem;
    border: 1px solid var(--border);
    border-radius: 6px;
    background: var(--surface);
  }

  /* A menu's parts, a line between them. */
  .menu-panel > :global(section) {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: 0.5rem;
  }

  .menu-panel > :global(section + section) {
    padding-top: 0.75rem;
    border-top: 1px solid var(--border);
  }

  .menu-panel :global(h2) {
    margin: 0;
    font-size: 0.9rem;
  }
</style>
