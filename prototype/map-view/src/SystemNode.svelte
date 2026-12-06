<script>
  // PROTOTYPE system card. Plain Svelte + CSS: this is the bit Svelte Flow makes easy.
  import { Handle, Position } from '@xyflow/svelte';
  import { CLASS_COLOURS } from './chain.js';
  let { data } = $props();
  const colour = $derived(CLASS_COLOURS[data.cls]);
</script>

<Handle type="target" position={Position.Left} />
{#if data.compact}
  <div class="pill" class:home={data.home} style="--c:{colour}">
    <b>{data.cls}</b>
    <span class="name">{data.name}</span>
    {#if data.unscanned}<span class="new">{data.unscanned}</span>{/if}
  </div>
{:else}
  <div class="card" class:home={data.home} class:pinned={data.pinned} style="--c:{colour}">
    <div class="badge">{data.cls}</div>
    <div class="body">
      <div class="name">
        {#if data.home}<span title="home">⌂</span>{/if}
        {#if data.pinned}<span title="pinned">◆</span>{/if}
        {data.name}
      </div>
      <div class="meta">
        <span>{data.sigs} sigs</span>
        {#if data.unscanned}<span class="new">{data.unscanned} new</span>{/if}
        {#if data.effect}<span class="effect">{data.effect}</span>{/if}
      </div>
    </div>
    {#if data.chars}<div class="chars" title="characters here">{data.chars}</div>{/if}
  </div>
{/if}
<Handle type="source" position={Position.Right} />

<style>
  :global(.svelte-flow__handle) { opacity: 0; pointer-events: none; min-width: 0; min-height: 0; width: 1px; height: 1px; }
  :global(.svelte-flow__node-system) { padding: 0; border: none; background: none; }
  .card {
    display: flex; width: 156px; height: 44px; background: #161b22; border: 1px solid #30363d;
    border-radius: 6px; overflow: hidden; font-size: 12px; position: relative;
  }
  .card.home { border-color: var(--c); box-shadow: 0 0 0 1px var(--c); }
  .card.pinned { border-style: dashed; }
  .badge { width: 32px; display: grid; place-items: center; background: var(--c); color: #0d1117; font-weight: 800; font-size: 11px; }
  .body { padding: 4px 6px; min-width: 0; flex: 1; }
  .name { font-weight: 600; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; color: #f0f6fc; }
  .meta { display: flex; gap: 6px; color: #8b949e; font-size: 11px; white-space: nowrap; }
  .new { color: #e3b341; }
  .effect { color: #bc8cff; overflow: hidden; text-overflow: ellipsis; }
  .chars { position: absolute; right: 4px; top: 4px; background: #238636; color: white; border-radius: 8px; padding: 0 5px; font-size: 10px; font-weight: 700; }
  .pill {
    display: flex; align-items: center; gap: 4px; width: 92px; height: 18px; padding: 0 4px;
    background: #0d1117cc; border: 1px solid #ffffff22; border-left: 3px solid var(--c);
    border-radius: 3px; font-size: 10px; white-space: nowrap; overflow: hidden; color: #e6edf3;
  }
  .pill.home { border-color: var(--c); }
  .pill b { color: var(--c); }
  .pill .name { font-weight: 400; font-size: 10px; overflow: hidden; text-overflow: ellipsis; color: #e6edf3; }
</style>
