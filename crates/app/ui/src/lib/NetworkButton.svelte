<!--
  The Network menu's button: a wifi icon in the colour of `health`, crossed
  out once something has failed. `attrs` is the `DisclosureMenu` toggle's.
-->
<script lang="ts">
  import type { ComponentProps } from "svelte";
  import HealthButton from "./HealthButton.svelte";
  import type { NetworkHealth } from "./network";

  let {
    health,
    attrs,
  }: { health: NetworkHealth; attrs: ComponentProps<typeof HealthButton>["attrs"] } = $props();
</script>

<HealthButton name="Network" {health} {attrs}>
  {#snippet icon()}
    <!-- Lucide's "wifi" and "wifi-off" (see THIRD_PARTY_NOTICES). -->
    <g class:connecting={health.connecting}>
      {#if health.level === "failed"}
        <path d="M12 20h.01" />
        <path d="M8.5 16.429a5 5 0 0 1 7 0" />
        <path d="M5 12.859a10 10 0 0 1 5.17-2.69" />
        <path d="M19 12.859a10 10 0 0 0-2.007-1.523" />
        <path d="M2 8.82a15 15 0 0 1 4.177-2.643" />
        <path d="M22 8.82a15 15 0 0 0-11.288-3.764" />
        <path d="m2 2 20 20" />
      {:else}
        <path d="M12 20h.01" />
        <path d="M8.5 16.429a5 5 0 0 1 7 0" />
        <path d="M5 12.859a10 10 0 0 1 14 0" />
        <path d="M2 8.82a15 15 0 0 1 20 0" />
      {/if}
    </g>
  {/snippet}
</HealthButton>

<style>
  /* While connecting, the arcs light up from the dot outwards. */
  @media (prefers-reduced-motion: no-preference) {
    .connecting path {
      animation: search 1.6s infinite;
    }

    .connecting path:nth-child(2) {
      animation-delay: 0.2s;
    }

    .connecting path:nth-child(3) {
      animation-delay: 0.4s;
    }

    .connecting path:nth-child(4) {
      animation-delay: 0.6s;
    }
  }

  @keyframes search {
    0%,
    60%,
    100% {
      opacity: 1;
    }

    30% {
      opacity: 0.3;
    }
  }
</style>
