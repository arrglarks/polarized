<script lang="ts">
  // What static data says about a wormhole's hole type: how long it lasts,
  // the mass it takes, and the class it leads into.
  import type { HoleTypeDetails } from "./bindings";
  import ClassTag from "./ClassTag.svelte";
  import { lifetimeText, massText } from "./wormhole";

  let { details }: { details: HoleTypeDetails } = $props();
</script>

<p class="facts">
  {lifetimeText(details.lifetime_minutes)}
  · {massText(details.max_mass_kg)}
  · jump {massText(details.max_jump_mass_kg)} ({details.size})
  {#if details.class}
    · to <ClassTag cls={details.class} />
  {/if}
</p>

<style>
  .facts {
    margin: 0;
    color: var(--muted);
    font-size: 0.85rem;
  }
</style>
