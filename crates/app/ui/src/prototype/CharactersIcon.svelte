<!-- PROTOTYPE, throwaway: the Characters button's icon, like the Network
     button's: coloured by level, and crossed out when it is red. Lucide's
     "users", "rocket" and "id-card". -->
<script lang="ts">
  import type { Level } from "./health";
  import type { IconName } from "./params.svelte";
  let { icon, level }: { icon: IconName; level: Level } = $props();
  const id = $props.id();
</script>

<svg
  data-level={level}
  viewBox="0 0 24 24"
  fill="none"
  stroke="currentColor"
  stroke-width="2"
  stroke-linecap="round"
  stroke-linejoin="round"
  aria-hidden="true"
>
  <!-- A gap along the line, as in Lucide's own crossed out icons. -->
  <mask {id} maskUnits="userSpaceOnUse" x="0" y="0" width="24" height="24">
    <rect width="24" height="24" fill="#fff" stroke="none" />
    <path d="m4.8 2 20 20" stroke="#000" stroke-width="2.5" />
  </mask>
  <g mask={level === "failed" ? `url(#${id})` : undefined}>
    {#if icon === "users"}
      <path d="M16 21v-2a4 4 0 0 0-4-4H6a4 4 0 0 0-4 4v2" />
      <path d="M16 3.128a4 4 0 0 1 0 7.744" />
      <path d="M22 21v-2a4 4 0 0 0-3-3.87" />
      <circle cx="9" cy="7" r="4" />
    {:else if icon === "rocket"}
      <path d="M12 15v5s3.03-.55 4-2c1.08-1.62 0-5 0-5" />
      <path d="M4.5 16.5c-1.5 1.26-2 5-2 5s3.74-.5 5-2c.71-.84.7-2.13-.09-2.91a2.18 2.18 0 0 0-2.91-.09" />
      <path d="M9 12a22 22 0 0 1 2-3.95A12.88 12.88 0 0 1 22 2c0 2.72-.78 7.5-6 11a22.4 22.4 0 0 1-4 2z" />
      <path d="M9 12H4s.55-3.03 2-4c1.62-1.08 5 .05 5 .05" />
    {:else}
      <path d="M13 19a4 4 0 0 0-8 0" />
      <path d="M16 10h2" />
      <path d="M16 14h2" />
      <circle cx="9" cy="12" r="3" />
      <rect x="2" y="5" width="20" height="14" rx="2" />
    {/if}
  </g>
  {#if level === "failed"}<path d="m2 2 20 20" />{/if}
</svg>

<style>
  svg {
    display: block;
    width: 1.2rem;
    height: 1.2rem;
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
</style>
