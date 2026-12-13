<script lang="ts">
  // PROTOTYPE (#181): the join dialog, per variant.
  import JoinA from "./A/JoinA.svelte";
  import WizardB from "./B/WizardB.svelte";
  import JoinC from "./C/JoinC.svelte";
  import { proto } from "./state.svelte";

  let { onClose }: { onClose: () => void } = $props();
</script>

{#if proto.variant === "A"}<JoinA {onClose} />{:else if proto.variant === "B"}<WizardB mode="join" {onClose} />{:else}<JoinC {onClose} />{/if}
