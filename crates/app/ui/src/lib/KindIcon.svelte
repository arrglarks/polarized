<!--
  A signature kind's icon (#350), in the colour of the text around it: its
  shape tells the kinds apart. It is hidden from screen readers, so whatever
  shows it names the kind. The paths are Lucide's (see THIRD_PARTY_NOTICES),
  but for the wormhole's spiral and the anomaly marker, which are our own.
-->
<script lang="ts">
  import type { KindName } from "./signatureKind";

  let { kind }: { kind: KindName } = $props();

  /** An anomaly of a group: the group's icon, smaller, with a marker. */
  const marked = $derived(kind === "Combat anomaly" || kind === "Ore anomaly");
</script>

<svg
  viewBox="0 0 24 24"
  fill="none"
  stroke="currentColor"
  stroke-width="2"
  stroke-linecap="round"
  stroke-linejoin="round"
  aria-hidden="true"
>
  {#if marked}
    <circle cx="20.5" cy="3.5" r="3.5" fill="currentColor" stroke="none" />
  {/if}
  <g transform={marked ? "translate(0 4.8) scale(0.8)" : undefined}>
    {#if kind === "Unknown"}
      <circle cx="12" cy="12" r="10" />
      <path d="M9 9.5a3 2.5 0 0 1 6 0c0 2-2 2-3 3.5" />
      <path d="M12 17h.01" />
    {:else if kind === "Wormhole"}
      <path d="M12 11a2 2 0 0 0-4 0a4 4 0 0 0 8 0a6 6 0 0 0-12 0a8 8 0 0 0 16 0" />
    {:else if kind === "Data"}
      <ellipse cx="12" cy="5" rx="9" ry="3" />
      <path d="M3 5v14a9 3 0 0 0 18 0V5" />
      <path d="M3 12a9 3 0 0 0 18 0" />
    {:else if kind === "Relic"}
      <path d="M10 2v5.632c0 .424-.272.795-.653.982A6 6 0 0 0 6 14c.006 4 3 7 5 8" />
      <path d="M10 5H8a2 2 0 0 0 0 4h.68" />
      <path d="M14 2v5.632c0 .424.272.795.652.982A6 6 0 0 1 18 14c0 4-3 7-5 8" />
      <path d="M14 5h2a2 2 0 0 1 0 4h-.68" />
      <path d="M18 22H6" />
      <path d="M9 2h6" />
    {:else if kind === "Gas"}
      <path d="M17.5 19H9a7 7 0 1 1 6.71-9h1.79a4.5 4.5 0 1 1 0 9" />
    {:else if kind === "Combat" || kind === "Combat anomaly"}
      <path d="m13 19 6-6" />
      <path d="M14.5 17.5 3.586 6.586A2 2 0 0 1 3 5.172V3h2.172a2 2 0 0 1 1.414.586L17.5 14.5" />
      <path
        d="m14.828 6.172 2.586-2.586A2 2 0 0 1 18.828 3H21v2.172a2 2 0 0 1-.586 1.414l-2.586 2.586"
      />
      <path d="m16 16 4 4" />
      <path d="m19 21 2-2" />
      <path d="m5 14 4 4" />
      <path d="m5 21-2-2" />
      <path d="M7.5 16.5 4 20" />
    {:else if kind === "Ore" || kind === "Ore anomaly"}
      <path d="m14 13-8.381 8.38a1 1 0 0 1-3.001-3L11 9.999" />
      <path
        d="M15.973 4.027A13 13 0 0 0 5.902 2.373c-1.398.342-1.092 2.158.277 2.601a19.9 19.9 0 0 1 5.822 3.024"
      />
      <path
        d="M16.001 11.999a19.9 19.9 0 0 1 3.024 5.824c.444 1.369 2.26 1.676 2.603.278A13 13 0 0 0 20 8.069"
      />
      <path
        d="M18.352 3.352a1.205 1.205 0 0 0-1.704 0l-5.296 5.296a1.205 1.205 0 0 0 0 1.704l2.296 2.296a1.205 1.205 0 0 0 1.704 0l5.296-5.296a1.205 1.205 0 0 0 0-1.704z"
      />
    {:else}
      <path d="M19.07 4.93A10 10 0 0 0 6.99 3.34" />
      <path d="M4 6h.01" />
      <path d="M2.29 9.62a10 10 0 1 0 19.02-1.27" />
      <path d="M16.24 7.76a6 6 0 1 0-8.01 8.91" />
      <path d="M12 18h.01" />
      <path d="M17.99 11.66a6 6 0 0 1-2.22 5.01" />
      <circle cx="12" cy="12" r="2" />
      <path d="m13.41 10.59 5.66-5.66" />
    {/if}
  </g>
</svg>

<style>
  svg {
    flex: none;
    display: block;
    width: 1.15rem;
    height: 1.15rem;
  }
</style>
