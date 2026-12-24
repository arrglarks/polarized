<script lang="ts">
  // One EVE-Scout hub's dead ends folded into a card (spec #131 §12.3):
  // how many, and how many of each class. A click unfolds them on this
  // screen only.
  import { Handle, Position, type NodeProps } from "@xyflow/svelte";
  // A 64px copy (#267): WebKitGTK pixelates the 192px original when it shrinks it,
  // and 64px stays sharp enough when the map is zoomed in.
  import dog from "../assets/eve-scout-dog-64.png";
  import EveScoutBadge from "./EveScoutBadge.svelte";
  import { SHOW_EVE_SCOUT_LOGO } from "./eveScout";
  import { countsText } from "./folding";
  import type { GroupNode } from "./flow";

  import CardKills from "../prototype-kills/CardKills.svelte"; // PROTOTYPE (#390)

  let { data, sourcePosition, targetPosition }: NodeProps<GroupNode> = $props();
  const group = $derived(data.group);
</script>

<Handle type="target" position={targetPosition ?? Position.Left} />
<div class="card" title="Dead ends EVE-Scout lists off this hub. Click to unfold them here.">
  <div class="badge">
    {#if SHOW_EVE_SCOUT_LOGO}
      <img src={dog} alt="EVE-Scout" />
    {:else}
      <div class="sideways"><EveScoutBadge /></div>
    {/if}
  </div>
  <div class="body">
    <div class="name"><CardKills systems={group.systems} spot="name" />{group.systems.length} more from EVE-Scout</div>
    <div class="meta">{countsText(group)}</div>
  </div>
  <CardKills systems={group.systems} spot="strip" />
</div>
<CardKills systems={group.systems} spot="edge" />
<Handle type="source" position={sourcePosition ?? Position.Right} />

<style>
  :global(.svelte-flow__node-deadEnds) {
    padding: 0;
    border: none;
    background: none;
    cursor: pointer;
  }

  .card {
    display: flex;
    width: 168px;
    height: 64px;
    background: var(--surface);
    color: var(--text);
    border: 1px dashed var(--es);
    border-radius: 6px;
    overflow: hidden;
    font-size: 12px;
  }

  .badge {
    flex: none;
    width: 34px;
    display: grid;
    place-items: center;
    background: var(--es);
  }

  .badge img {
    width: 26px;
    height: 26px;
  }

  /* Reads bottom to top: the strip is too narrow for the text across. */
  .sideways {
    writing-mode: vertical-rl;
    transform: rotate(180deg);
    font-size: 10px;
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

  .meta {
    color: var(--muted);
    font-size: 11px;
  }
</style>
