<script>
  // PROTOTYPE variant: Cytoscape.js. Systems are canvas-drawn nodes styled with
  // Cytoscape's own stylesheet language (no HTML/CSS inside nodes).
  import cytoscape from 'cytoscape';
  import { layout, MASS_COLOURS, COLLAPSED_COLOUR, CLASS_COLOURS } from './chain.js';

  let { map, compact = false, relayout = 0, tick = null, onrendered } = $props();
  const size = compact ? { w: 92, h: 18, nodesep: 4, ranksep: 18 } : { w: 156, h: 44, nodesep: 12, ranksep: 44 };
  let el;
  let cy;

  const nodeData = (s) => ({
    ...s,
    colour: CLASS_COLOURS[s.cls],
    label: compact
      ? `${s.cls} ${s.name}${s.unscanned ? `  ${s.unscanned}` : ''}`
      : `${s.home ? '⌂ ' : ''}${s.pinned ? '◆ ' : ''}${s.cls}  ${s.name}${s.chars ? `  [${s.chars}]` : ''}\n${s.sigs} sigs${s.unscanned ? ` · ${s.unscanned} new` : ''}${s.effect ? ` · ${s.effect}` : ''}`,
  });
  const edgeData = (c) => ({
    ...c,
    colour: c.collapsed ? COLLAPSED_COLOUR : MASS_COLOURS[c.mass],
    width: c.frigate ? 1 : compact ? 2 : 3,
    style: c.collapsed ? 'dotted' : c.eol ? 'dashed' : 'solid',
    opacity: c.collapsed ? 0.6 : 1,
  });

  $effect(() => {
    const t0 = performance.now();
    const pos = layout(map.systems, map.connections, size);
    cy = cytoscape({
      container: el,
      minZoom: 0.1,
      maxZoom: 3,
      boxSelectionEnabled: false,
      autounselectify: compact,
      elements: [
        ...map.systems.map((s) => ({ data: nodeData(s), position: { x: pos[s.id].x + size.w / 2, y: pos[s.id].y + size.h / 2 } })),
        ...map.connections.map((c) => ({ data: edgeData(c) })),
      ],
      layout: { name: 'preset', fit: true, padding: 20 },
      style: [
        {
          selector: 'node',
          style: {
            shape: 'round-rectangle',
            width: size.w,
            height: size.h,
            'background-color': compact ? '#0d1117' : '#161b22',
            'background-opacity': compact ? 0.8 : 1,
            'border-width': compact ? 1 : 1,
            'border-color': '#30363d',
            label: 'data(label)',
            color: '#e6edf3',
            'font-size': compact ? 9 : 11,
            'font-family': 'system-ui, sans-serif',
            'text-wrap': 'wrap',
            'text-max-width': size.w - 10,
            'text-valign': 'center',
            'text-halign': 'center',
            'line-height': 1.4,
          },
        },
        // The class colour: Cytoscape can't colour one side of a border, so the whole border takes it.
        { selector: 'node', style: { 'border-color': 'data(colour)', 'border-width': compact ? 1.5 : 2 } },
        { selector: 'node[?home]', style: { 'border-width': 4 } },
        { selector: 'node[?pinned]', style: { 'border-style': 'dashed' } },
        { selector: 'node:selected', style: { 'overlay-color': '#1f6feb', 'overlay-opacity': 0.25 } },
        {
          selector: 'edge',
          style: {
            // Leave from the right side, arrive at the left, like the Svelte Flow handles.
            'curve-style': 'unbundled-bezier',
            'control-point-distances': 0,
            'source-endpoint': '50% 0%',
            'target-endpoint': '-50% 0%',
            'line-color': 'data(colour)',
            width: 'data(width)',
            'line-style': 'data(style)',
            'line-dash-pattern': [7, 5],
            opacity: 'data(opacity)',
          },
        },
        { selector: 'edge[?collapsed]', style: { 'line-dash-pattern': [2, 4] } },
      ],
    });
    if (compact && cy.zoom() < 0.9) { cy.zoom(0.9); cy.center(); }
    requestAnimationFrame(() => requestAnimationFrame(() => onrendered?.(performance.now() - t0)));
    return () => cy.destroy();
  });

  // Auto-layout button.
  let lastRelayout = relayout;
  $effect(() => {
    if (relayout === lastRelayout || !cy) return;
    lastRelayout = relayout;
    const pos = layout(map.systems, map.connections, size);
    cy.batch(() => cy.nodes().forEach((n) => n.position({ x: pos[n.id()].x + size.w / 2, y: pos[n.id()].y + size.h / 2 })));
    cy.fit(undefined, 20);
  });

  // Live updates: mutate element data in place.
  $effect(() => {
    if (!tick || !cy) return;
    cy.getElementById(tick.connection.id).data(edgeData(tick.connection));
    cy.getElementById(tick.system.id).data(nodeData(tick.system));
  });
</script>

<div class="cy" bind:this={el}></div>

<style>
  .cy { width: 100%; height: 100%; }
</style>
