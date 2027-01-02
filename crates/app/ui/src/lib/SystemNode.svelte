<script lang="ts">
  import { Handle, Position, type NodeProps } from "@xyflow/svelte";
  // A 64px copy (#267): WebKitGTK pixelates the 192px original when it shrinks it,
  // and 64px stays sharp enough when the map is zoomed in.
  import dog from "../assets/eve-scout-dog-64.png";
  import type { SystemNode } from "./flow";
  import { clock } from "./clock.svelte";
  import { agoText } from "./ago";
  import { staleText, shipText } from "./presence";
  import { classColour } from "./classColour";
  import ClassTag from "./ClassTag.svelte";
  import EveScoutBadge from "./EveScoutBadge.svelte";
  import ExitTags from "./ExitTags.svelte";
  import KillStrip from "./KillStrip.svelte";
  import { SHOW_EVE_SCOUT_LOGO } from "./eveScout";
  // PROTOTYPE #805
  import { params } from "../prototype/params.svelte";
  import { signatures } from "../prototype/signatures.svelte";

  let { data, selected }: NodeProps<SystemNode> = $props();
  const card = $derived(data.card);
  const characters = $derived(data.characters ?? []);
  // PROTOTYPE #805
  const ways = $derived(signatures.into(card.id));
  const waysTitle = $derived(ways.map((w) => w.title).join("\n"));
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
</script>

<Handle type="target" position={Position.Left} />
<!-- The class's colour (#351) fills the badge and draws the home outline. -->
<div
  class="card"
  style:--class-colour={classColour(card.class)}
  class:home={card.home}
  class:pinned={card.pinned}
  class:selected
  title={card.notes ?? undefined}
>
  <div class="badge">
    {#if params.variant === "B" && ways.length > 0}
      <div class="stack" title={waysTitle}>
        <div>{card.class ?? "?"}</div>
        <!-- The full ID in two lines. -->
        {#each ways[0].sig.split("-") as part, i (i)}<div class="sig">{part}</div>{/each}
        {#if ways[0].back}<div class="sig back">↩{ways[0].back.slice(0, 3)}</div>{/if}
        {#if ways.length > 1}<div class="sig back">+{ways.length - 1}</div>{/if}
      </div>
    {:else}
      {card.class ?? "?"}
    {/if}
  </div>
  <div class="body">
    <div class="name">
      {#if params.variant === "A" && ways.length > 0}
        <span class="way" title={waysTitle}
          ><span class="sig">{ways[0].sig}</span>{#if ways.length > 1}<span class="back">+{ways.length - 1}</span>{/if}{#if ways[0].back}<span class="sig back">↩{ways[0].back}</span>{/if}</span>
      {/if}
      {#if card.home}<span class="mark" title="Home">⌂</span>{/if}
      {#if card.pinned}<span class="mark" title="Pinned">◆</span>{/if}
      {card.name}
      {#if card.label}<span class="label">{card.label}</span>{/if}
    </div>
    <div class="meta" class:short={first !== null}>
      {#each card.statics as s (s.code)}
        <ClassTag cls={s.class} text={s.class ?? s.code} title="Static {s.code}" />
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
  {#if data.kills}<KillStrip kills={data.kills} />{/if}
</div>
{#if card.hub}
  <!-- An EVE-Scout hub: badged, never dimmed (spec #131 §12.1). -->
  {#if SHOW_EVE_SCOUT_LOGO}
    <img class="hub-dog" src={dog} alt="EVE-Scout" title="Connections here come from EVE-Scout" />
  {:else}
    <div class="hub-text"><EveScoutBadge title="Connections here come from EVE-Scout" /></div>
  {/if}
{/if}
{#if params.variant === "C" && ways.length > 0}
  <div class="tabs">
    {#each ways as way (way.line + way.title)}
      <div class="tab sig" class:loop={way.loop} title={way.title}>
        {way.sig}{#if way.back}<span class="back">{" "}↩{way.back}</span>{/if}
      </div>
    {/each}
  </div>
{/if}
<ExitTags exits={data.exits} />
<Handle type="source" position={Position.Right} />

<style>
  /* PROTOTYPE #805 */
  .sig {
    font-family: ui-monospace, monospace;
    font-weight: 700;
  }

  .back {
    font-weight: 400;
    opacity: 0.75;
  }

  .way {
    margin-right: 2px;
  }

  .way > .back {
    margin-left: 3px;
    font-size: 10px;
  }

  .stack {
    display: grid;
    justify-items: center;
    line-height: 13px;
  }

  .stack .sig {
    font-size: 10px;
    line-height: 11px;
  }

  /* In the 14 px between two cards of a column. */
  .tabs {
    position: absolute;
    bottom: calc(100% - 1px);
    left: 8px;
    display: flex;
    gap: 3px;
  }

  .tab {
    height: 13px;
    padding: 0 5px;
    border: 1px solid var(--border);
    border-bottom: none;
    border-radius: 4px 4px 0 0;
    background: var(--surface);
    font-size: 10px;
    line-height: 12px;
    white-space: nowrap;
  }

  .tab.loop {
    border-style: dashed;
    color: var(--muted);
  }

  /* Nobody sees them. Svelte Flow draws a line only between cards that have
     handles; where they are doesn't matter, as the layout routes the lines. */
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

  .card.home {
    --ring: color-mix(in srgb, var(--class-colour), #000 var(--class-ring-shade));
    border-color: var(--ring);
    box-shadow: 0 0 0 1px var(--ring);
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
    background: var(--class-colour);
    color: var(--class-text);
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

  .meta :global(.class-tag) {
    line-height: 13px;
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

  /* Mostly above the card, so it doesn't cover the system's name. */
  .hub-text {
    position: absolute;
    bottom: calc(100% - 4px);
    right: -8px;
    font-size: 10px;
    line-height: 1;
    pointer-events: none;
  }

  .ship,
  .age {
    color: var(--muted);
    overflow: hidden;
    text-overflow: ellipsis;
  }
</style>
