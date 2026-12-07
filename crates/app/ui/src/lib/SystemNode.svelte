<script lang="ts">
  import { Handle, Position, type NodeProps } from "@xyflow/svelte";
  import type { SystemNode } from "./flow";

  let { data, selected }: NodeProps<SystemNode> = $props();
  const card = $derived(data.card);
  const kind = $derived(classKind(card.class));

  /** Colour group for a class badge. */
  function classKind(cls: string | null): string {
    if (cls === null) return "unknown";
    if (cls === "HS") return "hs";
    if (cls === "LS") return "ls";
    if (cls === "NS" || cls === "Pochven") return "ns";
    return "wh";
  }
</script>

<Handle type="target" position={Position.Left} />
<div
  class="card {kind}"
  class:home={card.home}
  class:pinned={card.pinned}
  class:selected
  title={card.notes ?? undefined}
>
  <div class="badge">{card.class ?? "?"}</div>
  <div class="body">
    <div class="name">
      {#if card.home}<span class="mark" title="Home">⌂</span>{/if}
      {#if card.pinned}<span class="mark" title="Pinned">◆</span>{/if}
      {card.name}
      {#if card.label}<span class="label">{card.label}</span>{/if}
    </div>
    <div class="meta">
      {#each card.statics as s (s.code)}
        <span class="static" title="Static {s.code}">{s.leads_to ?? s.code}</span>
      {/each}
      {#if card.effect}<span class="effect">{card.effect}</span>{/if}
      {#if card.statics.length === 0 && !card.effect && card.region}
        <span class="region">{card.region}</span>
      {/if}
    </div>
  </div>
</div>
<Handle type="source" position={Position.Right} />

<style>
  :global(.svelte-flow__handle) {
    opacity: 0;
    pointer-events: none;
    min-width: 0;
    min-height: 0;
    width: 1px;
    height: 1px;
  }

  :global(.svelte-flow__node-system) {
    padding: 0;
    border: none;
    background: none;
    cursor: pointer;
  }

  .card {
    --c: #8b949e;
    display: flex;
    width: 168px;
    height: 64px;
    background: var(--surface);
    color: var(--text);
    border: 1px solid var(--border);
    border-radius: 6px;
    overflow: hidden;
    font-size: 12px;
  }

  .card.hs {
    --c: #3fb950;
  }
  .card.ls {
    --c: #d29922;
  }
  .card.ns {
    --c: #f85149;
  }
  .card.wh {
    --c: #58a6ff;
  }

  .card.home {
    border-color: var(--c);
    box-shadow: 0 0 0 1px var(--c);
  }

  .card.pinned {
    border-style: dashed;
  }

  .card.selected {
    outline: 2px solid var(--accent);
    outline-offset: 1px;
  }

  .badge {
    flex: none;
    width: 34px;
    display: grid;
    place-items: center;
    background: var(--c);
    color: #0d1117;
    font-weight: 800;
    font-size: 11px;
  }

  .body {
    flex: 1;
    min-width: 0;
    padding: 4px 6px;
    display: grid;
    align-content: center;
    gap: 2px;
  }

  .name {
    font-weight: 600;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .label {
    font-weight: 400;
    color: var(--accent);
  }

  .meta {
    display: flex;
    flex-wrap: wrap;
    gap: 2px 6px;
    color: var(--muted);
    font-size: 11px;
    overflow: hidden;
    max-height: 30px;
  }

  .effect {
    color: #bc8cff;
  }
</style>
