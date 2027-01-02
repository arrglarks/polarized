<script lang="ts">
  // Settings that belong together under one name, within a group of the
  // Settings panel: "Warn with", and then what with.
  import type { Snippet } from "svelte";

  let { label, children }: { label: string; children: Snippet } = $props();
</script>

<div role="group" aria-label={label}>
  <span>{label}</span>
  {@render children()}
</div>

<style>
  div {
    display: grid;
    gap: 0.3rem;
  }
</style>
