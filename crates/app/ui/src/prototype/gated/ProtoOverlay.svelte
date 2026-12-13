<script lang="ts">
  // PROTOTYPE (#181): mounted over the map. A: notices only. B: notices,
  // a banner, blocking alerts and the switch-on dialog. C: the access hub
  // (its messages go to the hub's log and the header badge).
  import AlertsB from "./B/AlertsB.svelte";
  import GateFlowB from "./B/GateFlowB.svelte";
  import HubC from "./C/HubC.svelte";
  import Toasts from "./Toasts.svelte";
  import { proto } from "./state.svelte";
</script>

{#if proto.variant !== "C"}<Toasts />{/if}
{#if proto.variant === "B"}
  <AlertsB />
  {#if proto.gateFlow}
    {#key proto.gateFlow.charId}<GateFlowB />{/key}
  {/if}
{/if}
{#if proto.variant === "C"}<HubC />{/if}
