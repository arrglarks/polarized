<script lang="ts">
  // PROTOTYPE (throwaway, #73): how an unknown system looks and behaves in
  // the map view. Three variants of the map canvas, switchable via
  // `?variant=`, on stub data with no Tauri:
  //   A  ghost card: one full-size dashed card per unknown, laid out in the tree
  //   B  grouped card: one card per system listing all its unknowns as rows
  //   C  edge tabs: no node, "?" tabs hang off the real card; layout untouched
  // In every variant clicking an unknown opens its panel but does not change
  // the selected system (paste target). Resolve one via "Leads to".
  import {
    Background,
    Controls,
    SvelteFlow,
    type Edge,
    type EdgeTypes,
    type Node,
    type NodeTypes,
  } from "@xyflow/svelte";
  import "@xyflow/svelte/dist/style.css";
  import { onMount } from "svelte";
  import { useClock } from "../../lib/clock.svelte";
  import ConnectionPathLine from "./QuietConnectionPath.svelte";
  import { layout } from "../../lib/layout";
  import SystemNodeCard from "../../lib/SystemNode.svelte";
  import PrototypeSwitcher from "../PrototypeSwitcher.svelte";
  import { initialUnknowns, initialView, resolve, unknownLine, type Unknown } from "./stub";
  import SystemWithTags from "./SystemWithTags.svelte";
  import UnknownCard from "./UnknownCard.svelte";
  import UnknownEdge from "./UnknownEdge.svelte";
  import UnknownGroup from "./UnknownGroup.svelte";
  import UnknownPanel from "./UnknownPanel.svelte";

  const VARIANTS = [
    { key: "A", name: "Ghost card per hole" },
    { key: "B", name: "Grouped card per system" },
    { key: "C", name: "Tabs on the real card" },
  ];

  onMount(useClock);

  let variant = $state(new URLSearchParams(location.search).get("variant") ?? "A");
  function setVariant(v: string) {
    variant = v;
    const p = new URLSearchParams(location.search);
    p.set("variant", v);
    history.replaceState(null, "", `?${p}`);
  }

  let view = $state.raw(initialView());
  let unknowns = $state.raw<Unknown[]>(initialUnknowns());
  let selected = $state<number | null>(view.selected);
  let openUnknown = $state<string | null>(null);
  let log = $state<string[]>([]);

  const open = $derived(unknowns.find((u) => u.key === openUnknown) ?? null);
  const selectedCard = $derived(view.systems.find((s) => s.id === selected) ?? null);
  const nameOf = (id: number) => view.systems.find((s) => s.id === id)?.name ?? String(id);

  const nodeTypes: NodeTypes = {
    system: SystemNodeCard,
    tagged: SystemWithTags,
    unknown: UnknownCard,
    unknownGroup: UnknownGroup,
  } as NodeTypes;
  const edgeTypes: EdgeTypes = { connection: ConnectionPathLine, unknown: UnknownEdge } as EdgeTypes;

  const FAKE = 2_000_000_000;

  function openIt(key: string) {
    openUnknown = key;
    log = [`opened unknown ${key} (selected system unchanged)`, ...log].slice(0, 6);
  }

  let nodes = $state.raw<Node[]>([]);
  let edges = $state.raw<Edge[]>([]);

  $effect(() => {
    const v = variant;
    const sel = selected;
    const openKey = openUnknown;
    const lines = new Map(view.connections.map((c) => [c.id, c]));

    // Fake systems and connections for the unknowns, so the real automatic
    // layout places them. Fake IDs sort after real ones: unknowns come last
    // among a system's children.
    const fakeSystems: { id: number }[] = [];
    const fakeConns: { id: string; a: number; b: number; collapsed: boolean }[] = [];
    const fakeNode = new Map<number, Node>();
    if (v === "A") {
      unknowns.forEach((u, i) => {
        const id = FAKE + i;
        fakeSystems.push({ id });
        fakeConns.push({ id: `u:${u.key}`, a: u.system, b: id, collapsed: false });
        fakeNode.set(id, {
          id: `u:${u.key}`,
          type: "unknown",
          position: { x: 0, y: 0 },
          data: { u },
          selected: openKey === u.key,
        });
      });
    } else if (v === "B") {
      const bySystem = Map.groupBy(unknowns, (u) => u.system);
      [...bySystem.entries()].forEach(([system, list], i) => {
        const id = FAKE + i;
        fakeSystems.push({ id });
        fakeConns.push({ id: `g:${system}`, a: system, b: id, collapsed: false });
        fakeNode.set(id, {
          id: `g:${system}`,
          type: "unknownGroup",
          position: { x: 0, y: 0 },
          data: { unknowns: list, open: openKey, onOpen: openIt },
          selectable: false,
        });
      });
    }

    const laid = layout({
      homes: view.systems.filter((s) => s.home).map((s) => s.id),
      systems: [...view.systems, ...fakeSystems],
      connections: [...view.connections, ...fakeConns],
    });

    const realNodes: Node[] = view.systems.map((card) => ({
      id: String(card.id),
      type: v === "C" ? "tagged" : "system",
      position: laid.positions[card.id],
      data:
        v === "C"
          ? {
              card,
              unknowns: unknowns.filter((u) => u.system === card.id),
              open: openKey,
              onOpen: openIt,
            }
          : { card },
      selected: card.id === sel,
    }));
    const extra = [...fakeNode.entries()].map(([id, n]) => ({ ...n, position: laid.positions[id] }));

    nodes = [...realNodes, ...extra];
    edges = laid.edges.map((e) => {
      const fake = e.source >= FAKE || e.target >= FAKE;
      const src = e.source >= FAKE ? fakeNode.get(e.source)!.id : String(e.source);
      const tgt = e.target >= FAKE ? fakeNode.get(e.target)!.id : String(e.target);
      if (fake && v === "A") {
        // The hole to an unknown system is drawn like any connection: its
        // countdown and mass on the line, from the signature's facts.
        const u = unknowns.find((x) => `u:${x.key}` === e.id)!;
        return {
          id: e.id,
          type: "connection",
          source: src,
          target: tgt,
          data: { collapsed: false, crossLink: false, line: unknownLine(u) },
          class: "unknown",
          selectable: false,
        };
      }
      return fake
        ? { id: e.id, type: "unknown", source: src, target: tgt, selectable: false }
        : {
            id: e.id,
            type: "connection",
            source: src,
            target: tgt,
            data: { collapsed: e.collapsed, crossLink: e.crossLink, line: lines.get(e.id)! },
            class: e.crossLink ? "cross-link" : "",
            selectable: false,
          };
    });
  });

  function onNodeClick(node: Node) {
    if (node.type === "unknown") {
      openIt(node.id.slice(2));
      return;
    }
    if (node.type === "unknownGroup") return;
    openUnknown = null;
    selected = Number(node.id);
    log = [`selected ${nameOf(selected)} (paste target)`, ...log].slice(0, 6);
  }

  function onResolve(u: Unknown, target: { id: number; name: string; class: string }) {
    const r = resolve(view, unknowns, u, target);
    view = r.view;
    unknowns = r.unknowns;
    openUnknown = null;
    log = [`resolved ${u.key} → ${target.name}`, ...log].slice(0, 6);
  }

  function reset() {
    view = initialView();
    unknowns = initialUnknowns();
    selected = view.selected;
    openUnknown = null;
    log = ["reset"];
  }
</script>

<div class="map-view">
  <div class="toolbar">
    <input disabled placeholder="Add a home" />
    <input disabled placeholder="Pin a system" />
    <span class="proto">PROTOTYPE #73 · unknown systems · <button onclick={reset}>reset</button></span>
  </div>

  <div class="canvas">
    {#key variant}
      <SvelteFlow
        bind:nodes
        bind:edges
        {nodeTypes}
        {edgeTypes}
        fitView
        minZoom={0.2}
        nodesDraggable={false}
        nodesConnectable={false}
        elementsSelectable={true}
        deleteKey={null}
        selectionKey={null}
        multiSelectionKey={null}
        proOptions={{ hideAttribution: true }}
        onnodeclick={({ node }) => onNodeClick(node)}
        onpaneclick={() => {
          openUnknown = null;
          selected = null;
        }}
      >
        <Background gap={24} />
        <Controls showLock={false} />
      </SvelteFlow>
    {/key}
    <pre class="state">selected (paste target): {selected === null ? "none" : nameOf(selected)}
open unknown: {openUnknown ?? "none"}
unknowns: {unknowns.map((u) => u.key.replace(/^\d+\//, nameOf(u.system) + "/")).join(", ") || "none"}
{log.join("\n")}</pre>
  </div>

  {#if open}
    {#key open.key}
      <UnknownPanel
        u={open}
        systemName={nameOf(open.system)}
        onResolve={(t) => onResolve(open, t)}
        onSelectSystem={() => {
          selected = open.system;
          openUnknown = null;
        }}
        onClose={() => (openUnknown = null)}
      />
    {/key}
  {:else if selectedCard}
    <aside class="panel">
      <h2>{selectedCard.name}</h2>
      <p class="muted">Selected: pastes go here. (Stub of SystemPanel.)</p>
      <h3>Unclaimed wormhole signatures</h3>
      {#each unknowns.filter((u) => u.system === selectedCard.id) as u (u.key)}
        <div class="sigrow">
          <code>{u.sig_id}</code>
          <span>{u.hole_type ?? "—"}</span>
          <button onclick={() => openIt(u.key)}>Leads to: Unknown ▸</button>
        </div>
      {:else}
        <p class="muted">None.</p>
      {/each}
    </aside>
  {/if}
</div>

<PrototypeSwitcher variants={VARIANTS} current={variant} onChange={setVariant} />

<style>
  .map-view {
    display: grid;
    grid-template-columns: 1fr 18rem;
    grid-template-rows: auto 1fr;
    height: 100vh;
  }
  .toolbar {
    grid-column: 1 / -1;
    display: flex;
    gap: 0.5rem;
    padding: 0.5rem 1rem;
    border-bottom: 1px solid var(--border);
    align-items: center;
  }
  .toolbar input {
    width: 16rem;
    font: inherit;
    padding: 0.3rem 0.5rem;
  }
  .proto {
    margin-left: auto;
    color: #ff2fa0;
    font-weight: 700;
  }
  .canvas {
    position: relative;
    min-height: 0;
  }
  .canvas :global(.svelte-flow) {
    --xy-background-color: var(--bg);
    --xy-edge-stroke: var(--muted);
    --xy-edge-stroke-width: 2;
  }
  .canvas :global(.svelte-flow__controls-button) {
    padding: 4px;
    border-radius: 0;
  }
  .canvas :global(.svelte-flow__edge-label) {
    font-size: 10px;
    color: var(--muted);
    background: var(--bg);
    padding: 0 3px;
    border-radius: 3px;
  }
  .canvas :global(.svelte-flow__edge.unknown path) {
    stroke-dasharray: 3 4;
  }
  .canvas :global(.svelte-flow__edge-path.life-eol) {
    stroke: var(--eol);
  }
  .canvas :global(.connection-label.life-eol) {
    color: var(--eol);
    font-weight: 600;
  }
  .canvas :global(.svelte-flow__edge-path.mass-reduced) {
    stroke-width: 3;
  }
  .canvas :global(.connection-label) {
    pointer-events: none !important;
  }
  .state {
    position: absolute;
    left: 8px;
    bottom: 8px;
    margin: 0;
    padding: 6px 8px;
    font-size: 11px;
    background: color-mix(in srgb, var(--surface) 90%, transparent);
    border: 1px solid var(--border);
    border-radius: 4px;
    pointer-events: none;
    z-index: 5;
  }
  .panel {
    border-left: 1px solid var(--border);
    padding: 0.75rem 1rem;
    background: var(--surface);
  }
  .panel h2 {
    margin: 0;
    font-size: 1rem;
  }
  .panel h3 {
    font-size: 0.85rem;
    margin: 1rem 0 0.25rem;
  }
  .muted {
    color: var(--muted);
    font-size: 0.85rem;
  }
  .sigrow {
    display: grid;
    grid-template-columns: 5rem 3rem 1fr;
    align-items: center;
    gap: 0.25rem;
    font-size: 0.85rem;
    padding: 2px 0;
  }
</style>
