<script lang="ts">
  // The active map drawn as a graph. Layout is automatic and the same for
  // every member (#17): nobody can drag systems; pan and zoom are local.
  import {
    Background,
    Controls,
    SvelteFlow,
    type NodeTypes,
  } from "@xyflow/svelte";
  import "@xyflow/svelte/dist/style.css";
  import { onMount, untrack } from "svelte";
  import { commands, events, type MapView, type Presence } from "./bindings";
  import {
    flowGraph,
    withPilots,
    type ConnectionEdge,
    type SystemNode,
  } from "./flow";
  import { isTextEntry } from "./paste";
  import { placePresence } from "./presence";
  import PresenceList from "./PresenceList.svelte";
  import { subscribe } from "./topic";
  import SystemNodeCard from "./SystemNode.svelte";
  import SystemPanel from "./SystemPanel.svelte";
  import SystemSearch from "./SystemSearch.svelte";

  let { view, onError }: { view: MapView; onError: (e: unknown) => void } =
    $props();

  const nodeTypes: NodeTypes = { system: SystemNodeCard };

  // The selected system lives in Rust: the paste target, which follows your
  // character's jumps; a click shows here before the push.
  // svelte-ignore state_referenced_locally
  let selected = $state<number | null>(view.selected);
  $effect(() => {
    selected = view.selected;
  });
  let nodes = $state.raw<SystemNode[]>([]);
  let edges = $state.raw<ConnectionEdge[]>([]);

  // Where your characters are. Staleness is worked out here from
  // `last_heard_at`, so time alone never needs a push.
  let presence = $state.raw<Presence | null>(null);
  let now = $state(Date.now());
  onMount(() => {
    const stop = subscribe(
      events.presence,
      commands.getPresence,
      (v) => (presence = v),
      onError,
    );
    const tick = setInterval(() => (now = Date.now()), 5000);
    return () => {
      stop();
      clearInterval(tick);
    };
  });
  const placed = $derived(
    placePresence(
      presence?.map_id === view.map_id ? presence.characters : [],
      view.systems.map((s) => s.id),
    ),
  );

  const selectedCard = $derived(
    view.systems.find((s) => s.id === selected) ?? null,
  );

  // Lay the whole map out again on every push. Reads `view` and `selected`,
  // writes `nodes` and `edges`, so the writes are untracked.
  $effect(() => {
    const graph = flowGraph(view, selected);
    untrack(() => {
      nodes = withPilots(graph.nodes, placed.onCards, now);
      edges = graph.edges;
    });
  });

  // Characters move without laying the map out again.
  $effect(() => {
    const onCards = placed.onCards;
    const at = now;
    untrack(() => {
      nodes = withPilots(nodes, onCards, at);
    });
  });

  async function select(systemId: number | null) {
    selected = systemId;
    try {
      await commands.selectSystem(view.map_id, systemId);
    } catch (e) {
      onError(e);
    }
  }

  /** Ctrl+V outside a text field: a probe scan for the selected system. */
  async function paste(event: ClipboardEvent) {
    if (isTextEntry(event.target as HTMLElement | null)) return;
    const text = event.clipboardData?.getData("text/plain") ?? "";
    if (text === "") return;
    event.preventDefault();
    try {
      await commands.pasteScan(view.map_id, selected, text);
    } catch (e) {
      onError(e);
    }
  }

  async function addHome(systemId: number) {
    try {
      await commands.addHome(view.map_id, systemId);
    } catch (e) {
      onError(e);
    }
  }

  async function pin(systemId: number) {
    try {
      await commands.pinSystem(view.map_id, systemId);
    } catch (e) {
      onError(e);
    }
  }
</script>

<svelte:window onpaste={paste} />

<div class="map-view" class:with-panel={selectedCard !== null}>
  <div class="toolbar">
    <div class="tool">
      <SystemSearch
        placeholder="Add a home"
        actionLabel="Add home"
        onPick={(hit) => addHome(hit.id)}
      />
    </div>
    <div class="tool">
      <SystemSearch
        placeholder="Pin a system"
        actionLabel="Pin"
        onPick={(hit) => pin(hit.id)}
      />
    </div>
    <div class="elsewhere">
      <PresenceList entries={placed.list} {now} />
    </div>
  </div>

  <div class="canvas">
    {#if view.systems.length === 0}
      <p class="hint">
        Add a home to start the map, then select a system to connect it to
        others.
      </p>
    {:else}
      <SvelteFlow
        bind:nodes
        bind:edges
        {nodeTypes}
        fitView
        minZoom={0.2}
        nodesDraggable={false}
        nodesConnectable={false}
        elementsSelectable={true}
        deleteKey={null}
        selectionKey={null}
        multiSelectionKey={null}
        proOptions={{ hideAttribution: true }}
        onnodeclick={({ node }) => select(Number(node.id))}
        onpaneclick={() => select(null)}
      >
        <Background gap={24} />
        <Controls showLock={false} />
      </SvelteFlow>
    {/if}
  </div>

  {#if selectedCard}
    {#key selectedCard.id}
      <SystemPanel
        mapId={view.map_id}
        card={selectedCard}
        onClose={() => select(null)}
        {onError}
      />
    {/key}
  {/if}
</div>

<style>
  .map-view {
    display: grid;
    grid-template-columns: 1fr;
    grid-template-rows: auto 1fr;
    height: 100%;
    min-height: 0;
  }

  .map-view.with-panel {
    grid-template-columns: 1fr 18rem;
  }

  .toolbar {
    grid-column: 1 / -1;
    display: flex;
    gap: 0.5rem;
    padding: 0.5rem 1rem;
    border-bottom: 1px solid var(--border);
  }

  .tool {
    width: 16rem;
  }

  .elsewhere {
    flex: 1;
    min-width: 0;
    align-self: center;
  }

  .canvas {
    position: relative;
    min-height: 0;
  }

  .hint {
    padding: 1rem;
    color: var(--muted);
  }

  .canvas :global(.svelte-flow) {
    --xy-background-color: var(--bg);
    --xy-edge-stroke: var(--muted);
    --xy-edge-stroke-width: 2;
  }

  /* The app's button padding would squash the control icons. */
  .canvas :global(.svelte-flow__controls-button) {
    padding: 4px;
    border-radius: 0;
  }

  .canvas :global(.svelte-flow__edge.collapsed path) {
    opacity: 0.35;
    stroke-dasharray: 3 5;
  }

  .canvas :global(.svelte-flow__edge.cross-link path) {
    stroke-dasharray: 8 4;
  }

  .canvas :global(.svelte-flow__edge-label) {
    font-size: 10px;
    color: var(--muted);
    background: var(--bg);
  }
</style>
