<!--
  Where an imported connection is from (spec #131 §12.7): EVE-Scout's entry
  for it, with a link to its website. The Source of its panel and its row.
-->
<script lang="ts">
  import { EVE_SCOUT_WEBSITE, openEveScout } from "./eveScout";

  let {
    entry,
    onError,
  }: {
    /** The entry, as `ConnectionLine.eve_scout_entry` has it. */
    entry: string;
    onError: (e: unknown) => void;
  } = $props();
</script>

<span>
  <a href={EVE_SCOUT_WEBSITE} onclick={(e) => openEveScout(e, onError)}>EVE-Scout</a>
  entry {entry}
</span>

<style>
  a {
    color: var(--es);
  }
</style>
