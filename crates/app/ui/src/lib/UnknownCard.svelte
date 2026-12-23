<script lang="ts">
  // An unknown system as a ghost card (#102, spec #100 §3.1): the size of a
  // system card, dashed, with no fill. Its badge is the class its hole type
  // leads to; EOL, mass and first seen stay off the card. Inferred values
  // (#258) are italic with a dotted underline. Once its class is known, the
  // badge and class are in the class's colour (#424), toned down when
  // inferred; the card stays dashed and unfilled, so it still reads as unknown.
  import { Handle, Position, type NodeProps } from "@xyflow/svelte";
  import type { UnknownNode } from "./flow";
  import { ghostBadge, ghostColour, ghostLine, type Shown } from "./unknown";

  let { data, selected, sourcePosition, targetPosition }: NodeProps<UnknownNode> = $props();
  const unknown = $derived(data.unknown);
  const badge = $derived(ghostBadge(unknown));
  const line = $derived(ghostLine(unknown));
  const colour = $derived(ghostColour(unknown));
</script>

{#snippet shown(value: Shown)}
  {#if value.inferred}<i class="inferred">{value.text}</i>{:else}{value.text}{/if}
{/snippet}

<Handle type="target" position={targetPosition ?? Position.Left} />
<!-- The class chip is a bare .class-tag, not ClassTag, so an inferred class
     keeps its inferred style inside it; it takes --class-colour from here. -->
<div class="ghost" class:classed={colour !== null} class:selected style:--class-colour={colour}>
  <div class="badge">{@render shown(badge)}</div>
  <div class="body">
    <div class="name"><span class="sig">{unknown.sig_id}</span> <em>unknown</em></div>
    <div class="meta">
      {@render shown(line.type)}{#if line.class}{" → "}<span class="class-tag">{@render shown(line.class)}</span>{/if}
    </div>
  </div>
</div>
<Handle type="source" position={sourcePosition ?? Position.Right} />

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
    background: none;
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

  .classed .badge {
    background: var(--class-colour);
    color: var(--class-text);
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
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .sig {
    font-weight: 700;
    font-family: ui-monospace, monospace;
    color: var(--text);
  }

  .meta {
    font-size: 11px;
  }

  .meta .class-tag {
    line-height: 13px;
  }

  .inferred {
    text-decoration: underline dotted;
    text-underline-offset: 2px;
  }
</style>
