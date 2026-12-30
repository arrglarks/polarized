<!--
  The popover of a top bar menu: a labelled region under its toggle, inside
  the window whatever the text size, scrolling when it is taller than the
  room below. It stays put when the toggle moves along its row of the bar.
  Put it in a DisclosureMenu's `children`.
-->
<script lang="ts">
  import type { Snippet } from "svelte";
  import { MARGIN, underToggle } from "./menuPlacement";

  let {
    label,
    name,
    width = "26rem",
    takesFocus = false,
    children,
  }: {
    /** The region's accessible name. */
    label: string;
    /** Which menu it is, as a class: "map-panel". */
    name: string;
    width?: string;
    /** A click on its text focuses the panel, so Esc still closes the menu.
     * For a panel with nothing in it to focus. */
    takesFocus?: boolean;
    children: Snippet;
  } = $props();
</script>

<!-- Only ever -1: focused by a click or from code, never by Tab. -->
<!-- svelte-ignore a11y_no_noninteractive_tabindex -->
<div
  class="menu-panel {name}"
  role="region"
  aria-label={label}
  tabindex={takesFocus ? -1 : undefined}
  style:width
  style:max-width="calc(100vw - {2 * MARGIN}px)"
  {@attach underToggle}
>
  {@render children()}
</div>

<style>
  .menu-panel {
    position: fixed;
    z-index: 10;
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    align-content: start;
    gap: 0.5rem;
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
