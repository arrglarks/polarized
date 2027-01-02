<!--
  A top bar menu's button that says how what its menu is about is doing: an
  icon in the colour of `health`, with what is wrong as its name and tooltip.
  `icon` draws in a 24×24 box, and differs in shape once it has failed, so
  that the colour isn't the only cue. `attrs` is the `DisclosureMenu` toggle's.
-->
<script lang="ts">
  import type { Snippet } from "svelte";
  import type { Health } from "./health";

  let {
    name,
    health,
    attrs,
    icon,
  }: {
    /** The menu's: "Network". */
    name: string;
    health: Health;
    attrs: { onclick: () => void; "aria-expanded": boolean; "data-menu-toggle": true };
    icon: Snippet;
  } = $props();

  const label = $derived(`${name}: ${health.text}`);
</script>

<button {...attrs} data-level={health.level} aria-label={label} title={label}>
  <svg
    viewBox="0 0 24 24"
    fill="none"
    stroke="currentColor"
    stroke-width="2"
    stroke-linecap="round"
    stroke-linejoin="round"
    aria-hidden="true"
  >
    {@render icon()}
  </svg>
</button>

<style>
  button {
    padding-inline: 0.5rem;
  }

  [data-level="ok"] {
    color: var(--network-ok);
  }

  [data-level="trouble"] {
    color: var(--network-trouble);
  }

  [data-level="failed"] {
    color: var(--network-failed);
  }

  svg {
    display: block;
    width: 1.2rem;
    height: 1.2rem;
  }
</style>
