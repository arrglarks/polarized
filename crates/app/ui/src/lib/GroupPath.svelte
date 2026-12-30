<script lang="ts">
  // The line from an EVE-Scout hub to its folded dead ends' card: drawn
  // thick in EVE-Scout's blue, with no countdown, and not clickable.
  import { BaseEdge, type EdgeProps } from "@xyflow/svelte";
  import type { GroupPath } from "./flow";
  import { svgPath } from "./picture";

  let { id, data }: EdgeProps<GroupPath> = $props();
</script>

<BaseEdge {id} path={svgPath(data!.route)} class="group-line" />
