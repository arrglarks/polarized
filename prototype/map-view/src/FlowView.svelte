<script>
  // PROTOTYPE variant: Svelte Flow. Systems are real Svelte components (HTML + CSS).
  import { SvelteFlow, Background, Controls, MiniMap } from '@xyflow/svelte';
  import '@xyflow/svelte/dist/style.css';
  import { untrack } from 'svelte';
  import SystemNode from './SystemNode.svelte';
  import { layout, MASS_COLOURS, COLLAPSED_COLOUR, CLASS_COLOURS } from './chain.js';

  let { map, compact = false, relayout = 0, tick = null, onrendered } = $props();
  const size = compact ? { w: 92, h: 18, nodesep: 4, ranksep: 18 } : { w: 156, h: 44, nodesep: 12, ranksep: 44 };
  const nodeTypes = { system: SystemNode };
  const t0 = performance.now();

  const edgeStyle = (c) => {
    const colour = c.collapsed ? COLLAPSED_COLOUR : MASS_COLOURS[c.mass];
    const width = (c.frigate ? 1 : compact ? 2 : 3);
    const dash = c.collapsed ? '2 4' : c.eol ? '7 5' : 'none';
    return `stroke:${colour};stroke-width:${width};stroke-dasharray:${dash};opacity:${c.collapsed ? 0.6 : 1}`;
  };
  const toEdge = (c) => ({ id: c.id, source: c.source, target: c.target, style: edgeStyle(c), selectable: false });
  const toNode = (s, pos) => ({ id: s.id, type: 'system', position: pos, data: { ...s, compact } });

  let pos = layout(map.systems, map.connections, size);
  let nodes = $state.raw(map.systems.map((s) => toNode(s, pos[s.id])));
  let edges = $state.raw(map.connections.map(toEdge));

  // Auto-layout button: recompute positions, discarding manual drags.
  let lastRelayout = relayout;
  $effect(() => {
    if (relayout === lastRelayout) return;
    lastRelayout = relayout;
    pos = layout(map.systems, map.connections, size);
    untrack(() => (nodes = nodes.map((n) => ({ ...n, position: pos[n.id] }))));
  });

  // Live updates: replace only the changed node and edge (immutable update, as Svelte Flow expects).
  $effect(() => {
    if (!tick) return;
    const { connection: c, system: s } = tick;
    untrack(() => {
      edges = edges.map((e) => (e.id === c.id ? toEdge(c) : e));
      nodes = nodes.map((nd) => (nd.id === s.id ? { ...nd, data: { ...s, compact } } : nd));
    });
  });

  $effect(() => { requestAnimationFrame(() => requestAnimationFrame(() => onrendered?.(performance.now() - t0))); });
</script>

<div class="wrap" class:compact>
  <SvelteFlow
    bind:nodes
    bind:edges
    {nodeTypes}
    fitView
    fitViewOptions={compact ? { minZoom: 0.9 } : undefined}
    minZoom={0.1}
    nodesConnectable={false}
    elementsSelectable={!compact}
    colorMode="dark"
    proOptions={{ hideAttribution: true }}
    onlyRenderVisibleElements={map.systems.length > 200}
  >
    {#if !compact}
      <Background gap={24} />
      <Controls showLock={false} />
      <MiniMap nodeColor={(n) => CLASS_COLOURS[n.data.cls]} pannable zoomable />
    {/if}
  </SvelteFlow>
</div>

<style>
  .wrap { width: 100%; height: 100%; }
  /* Overlay: transparent pane so the game shows through. */
  .compact :global(.svelte-flow) { background: transparent; --xy-background-color: transparent; }
</style>
