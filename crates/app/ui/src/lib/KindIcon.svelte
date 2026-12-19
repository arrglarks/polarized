<!--
  A signature kind's icon (#350, #365), in the colour of the text around it:
  its shape tells the kinds apart. A combat or ore anomaly has the same icon
  as the signature of its group. The icon is hidden from screen readers, so
  whatever shows it names the kind. The shapes are EVE's own icons redrawn,
  but for plain Anomaly's, which is Lucide's (see THIRD_PARTY_NOTICES for
  both), and Unknown's dot, which is ours.
-->
<script lang="ts">
  import type { KindName } from "./signatureKind";

  let { kind }: { kind: KindName } = $props();
</script>

<svg
  viewBox="0 0 16 16"
  fill="none"
  stroke="currentColor"
  stroke-width="1.2"
  stroke-linecap="round"
  stroke-linejoin="round"
  aria-hidden="true"
>
  {#if kind === "Unknown"}
    <circle cx="8" cy="8" r="5" fill="currentColor" stroke="none" />
  {:else if kind === "Wormhole"}
    <path
      d="M5.6 6.5Q5.3 3.8 8.6 0.6Q7.1 3.5 8.1 5.2Q10.3 3.5 14.7 4.8Q11.5 5 10.5 6.7Q13 7.7 14.1 12.2Q12.4 9.5 10.4 9.5Q10.7 12.2 7.4 15.4Q8.9 12.5 7.9 10.8Q5.7 12.5 1.3 11.2Q4.5 11 5.5 9.3Q3 8.3 1.9 3.8Q3.6 6.5 5.6 6.5Z"
      fill="currentColor"
      stroke="none"
    />
  {:else if kind === "Data"}
    <rect x="2" y="2" width="12" height="12" stroke-linejoin="miter" />
    <path
      d="M4.2 4.7h2v6.6h-2zM7 4.7h2v6.6H7zM9.8 4.7h2v6.6h-2z"
      fill="currentColor"
      stroke="none"
    />
  {:else if kind === "Relic"}
    <circle cx="8" cy="6.2" r="2.9" fill="currentColor" fill-opacity="0.3" />
    <path d="M1.6 4.6v1.2a6.4 6.4 0 0 0 12.8 0V4.6" stroke-width="1.5" />
  {:else if kind === "Gas"}
    <path
      d="M2.6 3.6C3.6 2 5.6 2.4 6.4 3.4Q8 4.6 9.6 3.4C10.4 2.4 12.4 2 13.4 3.6C14.3 5.4 13 6.9 11.9 7.7Q10.6 8.8 10.5 11C10.5 14.6 5.5 14.6 5.5 11Q5.4 8.8 4.1 7.7C3 6.9 1.7 5.4 2.6 3.6Z"
      fill="currentColor"
      fill-opacity="0.3"
    />
  {:else if kind === "Combat" || kind === "Combat anomaly"}
    <path
      d="M8 1.6 12 6.2H4ZM1.8 7.6H5.6L8 9.6l2.4-2H14.2L8 14.4Z"
      fill="currentColor"
      stroke="none"
    />
  {:else if kind === "Ore" || kind === "Ore anomaly"}
    <g fill="currentColor" fill-opacity="0.3">
      <ellipse cx="8" cy="4.9" rx="3.9" ry="2.8" />
      <ellipse cx="4.2" cy="11.2" rx="2.9" ry="2" />
      <ellipse cx="11.8" cy="11.2" rx="2.9" ry="2" />
    </g>
  {:else}
    <!-- Drawn on Lucide's grid of 24. -->
    <g transform="scale({2 / 3})" stroke-width="2">
      <path d="M19.07 4.93A10 10 0 0 0 6.99 3.34" />
      <path d="M4 6h.01" />
      <path d="M2.29 9.62a10 10 0 1 0 19.02-1.27" />
      <path d="M16.24 7.76a6 6 0 1 0-8.01 8.91" />
      <path d="M12 18h.01" />
      <path d="M17.99 11.66a6 6 0 0 1-2.22 5.01" />
      <circle cx="12" cy="12" r="2" />
      <path d="m13.41 10.59 5.66-5.66" />
    </g>
  {/if}
</svg>

<style>
  svg {
    flex: none;
    display: block;
    width: 1.15rem;
    height: 1.15rem;
  }
</style>
