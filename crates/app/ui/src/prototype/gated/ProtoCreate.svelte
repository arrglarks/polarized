<script lang="ts">
  // PROTOTYPE (#181): the create dialog, per variant.
  import CreateA from "./A/CreateA.svelte";
  import WizardB from "./B/WizardB.svelte";
  import CreateC from "./C/CreateC.svelte";
  import { proto } from "./state.svelte";

  let { onClose }: { onClose: () => void } = $props();
</script>

{#if proto.variant === "A"}<CreateA {onClose} />{:else if proto.variant === "B"}<WizardB mode="create" {onClose} />{:else}<CreateC {onClose} />{/if}
