<script lang="ts">
  // PROTOTYPE (#73) variant A: an unknown system as a full-size ghost card in
  // the tree, one per signature.
  import { Handle, Position, type NodeProps, type Node } from "@xyflow/svelte";
  import type { Unknown } from "./stub";

  let { data, selected }: NodeProps<Node<{ u: Unknown }, "unknown">> = $props();
  const u = $derived(data.u);
</script>

<Handle type="target" position={Position.Left} />
<div class="ghost" class:selected>
  <div class="badge">{u.leads_to ?? "?"}</div>
  <div class="body">
    <div class="name"><span class="sig">{u.sig_id}</span> <span class="unk">unknown</span></div>
    <div class="meta">
      <span>{u.hole_type ?? "type ?"}</span>
      {#if u.leads_to}<span>→ {u.leads_to}</span>{/if}
    </div>
  </div>
</div>
<Handle type="source" position={Position.Right} />

<style>
  :global(.svelte-flow__node-unknown) {
    padding: 0;
    border: none;
    background: none;
    cursor: pointer;
  }
  .ghost {
    display: flex;
    width: 168px;
    height: 64px;
    border: 1px dashed var(--muted);
    border-radius: 6px;
    overflow: hidden;
    font-size: 12px;
    color: var(--muted);
    background: color-mix(in srgb, var(--surface) 40%, transparent);
  }
  .ghost.selected {
    outline: 2px solid var(--accent);
    outline-offset: 1px;
  }
  .badge {
    flex: none;
    width: 34px;
    display: grid;
    place-items: center;
    border-right: 1px dashed var(--muted);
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
  .sig {
    font-weight: 600;
    font-family: ui-monospace, monospace;
    color: var(--text);
  }
  .unk {
    font-style: italic;
  }
  .meta {
    display: flex;
    flex-wrap: wrap;
    gap: 2px 6px;
    font-size: 11px;
  }
</style>
