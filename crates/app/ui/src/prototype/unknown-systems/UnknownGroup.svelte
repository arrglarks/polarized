<script lang="ts">
  // PROTOTYPE (#73) variant B: one grouped card per system listing all its
  // unknown holes; each row is clickable on its own.
  import { Handle, Position, type NodeProps, type Node } from "@xyflow/svelte";
  import type { Unknown } from "./stub";

  let {
    data,
  }: NodeProps<
    Node<{ unknowns: Unknown[]; open: string | null; onOpen: (key: string) => void }, "unknownGroup">
  > = $props();
  const shown = $derived(data.unknowns.slice(0, 3));
  const more = $derived(data.unknowns.length - shown.length);
</script>

<Handle type="target" position={Position.Left} />
<div class="group">
  {#each shown as u (u.key)}
    <button
      class="row"
      class:open={data.open === u.key}
      onclick={(e) => {
        e.stopPropagation();
        data.onOpen(u.key);
      }}
    >
      <span class="q">?</span>
      <span class="sig">{u.sig_id}</span>
      <span class="type">{u.hole_type ?? "—"}</span>
      <span class="to">{u.leads_to ? `→ ${u.leads_to}` : ""}</span>
      {#if u.eol}<span class="eol">EOL</span>{/if}
    </button>
  {/each}
  {#if more > 0}<div class="more">+{more} more</div>{/if}
</div>

<style>
  :global(.svelte-flow__node-unknownGroup) {
    padding: 0;
    border: none;
    background: none;
  }
  .group {
    width: 168px;
    height: 64px;
    display: grid;
    align-content: center;
    border-left: 3px dotted var(--muted);
    padding-left: 4px;
    font-size: 11px;
  }
  .row {
    all: unset;
    display: grid;
    grid-template-columns: 12px 58px 36px 1fr auto;
    gap: 4px;
    align-items: center;
    height: 18px;
    padding: 0 4px;
    border-radius: 3px;
    color: var(--muted);
    cursor: pointer;
  }
  .row:hover {
    background: color-mix(in srgb, var(--accent) 12%, transparent);
  }
  .row.open {
    background: color-mix(in srgb, var(--accent) 25%, transparent);
    color: var(--text);
  }
  .q {
    font-weight: 800;
  }
  .sig {
    font-family: ui-monospace, monospace;
  }
  .eol {
    color: var(--eol);
    font-weight: 600;
  }
  .more {
    color: var(--muted);
    padding-left: 20px;
  }
</style>
