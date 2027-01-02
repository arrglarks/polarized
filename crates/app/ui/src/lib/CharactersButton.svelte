<!--
  The Characters menu's button: an icon of people in the colour of `health`,
  crossed out once something has failed. `attrs` is the `DisclosureMenu`
  toggle's.
-->
<script lang="ts">
  import type { ComponentProps } from "svelte";
  import type { Health } from "./health";
  import HealthButton from "./HealthButton.svelte";

  let { health, attrs }: { health: Health; attrs: ComponentProps<typeof HealthButton>["attrs"] } =
    $props();

  const id = $props.id();
  const failed = $derived(health.level === "failed");
</script>

<HealthButton name="Characters" {health} {attrs}>
  {#snippet icon()}
    <!-- Lucide's "users" (see THIRD_PARTY_NOTICES). It has no crossed out one:
         the line, and the gap along it, are as in Lucide's "wifi-off". -->
    <mask {id} maskUnits="userSpaceOnUse" x="0" y="0" width="24" height="24">
      <rect width="24" height="24" fill="#fff" stroke="none" />
      <path d="m4.8 2 20 20" stroke="#000" stroke-width="2.5" />
    </mask>
    <g mask={failed ? `url(#${id})` : undefined}>
      <path d="M16 21v-2a4 4 0 0 0-4-4H6a4 4 0 0 0-4 4v2" />
      <path d="M16 3.128a4 4 0 0 1 0 7.744" />
      <path d="M22 21v-2a4 4 0 0 0-3-3.87" />
      <circle cx="9" cy="7" r="4" />
    </g>
    {#if failed}<path d="m2 2 20 20" />{/if}
  {/snippet}
</HealthButton>
