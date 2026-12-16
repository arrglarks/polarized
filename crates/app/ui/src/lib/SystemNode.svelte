<script lang="ts">
  import { Handle, Position, type NodeProps } from "@xyflow/svelte";
  // A 64px copy (#267): WebKitGTK pixelates the 192px original when it shrinks it,
  // and 64px stays sharp enough when the map is zoomed in.
  import dog from "../assets/eve-scout-dog-64.png";
  import type { SystemNode } from "./flow";
  import { clock } from "./clock.svelte";
  import { agoText } from "./ago";
  import { staleText, shipText } from "./presence";

  let { data, selected }: NodeProps<SystemNode> = $props();
  const card = $derived(data.card);
  const kind = $derived(classKind(card.class));
  const characters = $derived(data.characters ?? []);
  const now = $derived(clock.now);
  const first = $derived(characters[0] ?? null);
  /** Every character here, one per line, for the tooltip. */
  const charactersTitle = $derived(
    characters
      .map((p) => {
        const ship = shipText(p);
        const line = ship === "" ? p.name : `${p.name}: ${ship}`;
        return p.stale ? `${line} (${staleText(p, now)})` : line;
      })
      .join("\n"),
  );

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
    <div class="meta" class:short={first !== null}>
      {#each card.statics as s (s.code)}
        <span class="static" title="Static {s.code}">{s.class ?? s.code}</span>
      {/each}
      {#if card.effect}<span class="effect">{card.effect}</span>{/if}
      {#if card.statics.length === 0 && !card.effect && card.region}
        <span class="region">{card.region}</span>
      {/if}
    </div>
    {#if first}
      <div class="characters" class:stale={first.stale} title={charactersTitle}>
        <span class="character">{first.name}</span>
        {#if first.stale && !first.ours}
          <span class="age" title={staleText(first, now)}>{agoText(first.last_heard_at, now)}</span>
        {:else}
          <span class="ship">{shipText(first)}</span>
        {/if}
        {#if characters.length > 1}<span class="more">+{characters.length - 1}</span>{/if}
      </div>
    {/if}
  </div>
</div>
{#if card.hub}
  <!-- An EVE-Scout hub: badged, never dimmed (spec #131 §12.1). -->
  <img class="hub-dog" src={dog} alt="EVE-Scout" title="Connections here come from EVE-Scout" />
{/if}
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

  .meta.short {
    max-height: 14px;
  }

  .characters {
    display: flex;
    gap: 4px;
    font-size: 11px;
    white-space: nowrap;
    overflow: hidden;
  }

  .characters.stale {
    opacity: 0.5;
  }

  .character {
    font-weight: 600;
    color: var(--accent);
  }

  .hub-dog {
    position: absolute;
    top: -15px;
    right: -12px;
    width: 32px;
    height: 32px;
    /* A box-shadow on the round logo, not filter: drop-shadow(): WebKitGTK
       draws a filtered image at low quality and pixelates it (#267). */
    border-radius: 50%;
    box-shadow: 0 1px 2px rgba(0, 0, 0, 0.6);
    pointer-events: none;
  }

  .ship,
  .age {
    color: var(--muted);
    overflow: hidden;
    text-overflow: ellipsis;
  }
</style>
