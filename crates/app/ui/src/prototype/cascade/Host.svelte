<script lang="ts">
  // PROTOTYPE (#67): mounted in the map canvas. Shows B's dialog, C's
  // banner, and the undo toast both of them use after a removal.
  import { onDestroy } from "svelte";
  import BannerC from "./BannerC.svelte";
  import DialogB from "./DialogB.svelte";
  import { proto, undo } from "./state.svelte";

  /** How long undo stays offered. */
  const UNDO_MS = 15_000;
  let timer: ReturnType<typeof setTimeout> | undefined;
  $effect(() => {
    const u = proto.undo;
    clearTimeout(timer);
    if (u) timer = setTimeout(() => (proto.undo = null), UNDO_MS);
  });
  onDestroy(() => clearTimeout(timer));
</script>

{#if proto.pending && proto.variant === "B"}
  {#key proto.pending.sigIds.join()}
    <DialogB pending={proto.pending} />
  {/key}
{:else if proto.pending && proto.variant === "C"}
  <BannerC pending={proto.pending} />
{/if}

{#if proto.undo}
  {#key proto.undo.at}
    <div class="undo" role="status">
      <span>{proto.undo.text}</span>
      <button onclick={undo}>Undo</button>
      <span class="bar" style="animation-duration: {UNDO_MS}ms"></span>
    </div>
  {/key}
{/if}

<style>
  .undo {
    position: absolute;
    left: 1rem;
    bottom: 1rem;
    z-index: 10;
    display: flex;
    align-items: center;
    gap: 0.75rem;
    padding: 0.5rem 0.75rem;
    overflow: hidden;
    border: 1px solid var(--border);
    border-radius: 8px;
    background: var(--text);
    color: var(--bg);
    font-size: 0.9rem;
  }
  .undo button {
    border: none;
    background: none;
    color: var(--accent);
    font-weight: 600;
  }
  .bar {
    position: absolute;
    left: 0;
    bottom: 0;
    height: 3px;
    width: 100%;
    background: var(--accent);
    animation: shrink linear forwards;
    transform-origin: left;
  }
  @keyframes shrink {
    to {
      transform: scaleX(0);
    }
  }

  /* The subtree on the map, while B or C waits for a yes. */
  :global(.svelte-flow__node.cascade-doomed) {
    opacity: 0.55;
    outline: 2px dashed var(--danger);
    outline-offset: 3px;
    border-radius: 8px;
  }
  :global(.svelte-flow__node.cascade-doomed .name) {
    text-decoration: line-through;
  }
  :global(.svelte-flow__node.cascade-hover) {
    outline: 3px solid var(--accent);
    outline-offset: 3px;
    border-radius: 8px;
  }
  :global(.svelte-flow__edge.cascade-hover path.svelte-flow__edge-path) {
    stroke: var(--accent) !important;
    stroke-width: 4 !important;
  }
  :global(.svelte-flow__node.cascade-lonely) {
    outline: 2px dotted var(--muted);
    outline-offset: 3px;
    border-radius: 8px;
  }
  :global(.svelte-flow__edge.cascade-doomed path.svelte-flow__edge-path) {
    stroke: var(--danger) !important;
    stroke-dasharray: 6 4;
  }
</style>
