<script lang="ts">
  // PROTOTYPE (#390): pans to a system without selecting it, and rings it.
  import { useSvelteFlow } from "@xyflow/svelte";
  import { untrack } from "svelte";
  import { nodeOf, proto } from "./kills.svelte";
  let { has }: { has: (id: string) => boolean } = $props();
  const flow = useSvelteFlow();
  let done = proto.centre.n;
  $effect(() => {
    const { system, n } = proto.centre;
    if (n === done) return;
    done = n;
    untrack(() => {
      const id = nodeOf(system, has);
      const b = flow.getNodesBounds([id]);
      void flow.setCenter(b.x + b.width / 2, b.y + b.height / 2, { zoom: flow.getZoom(), duration: 300 });
      const el = document.querySelector<HTMLElement>(`.svelte-flow__node[data-id="${id}"]`);
      el?.animate(
        [{ boxShadow: "0 0 0 3px var(--danger)", borderRadius: "8px" }, { boxShadow: "0 0 0 14px transparent", borderRadius: "14px" }],
        { duration: 900, iterations: 2, delay: 250 },
      );
    });
  });
</script>
