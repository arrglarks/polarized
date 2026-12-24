<script lang="ts">
  // PROTOTYPE (#390): a system's recent kills in its panel.
  import { clock } from "../lib/clock.svelte";
  import { heat, iskText, killsOf, killsText, killUrl, openLink, proto, RECENT, shortAge, systemUrl, type Kill } from "./kills.svelte";

  let { system, spot }: { system: number; spot: "top" | "below" } = $props();
  const look = $derived(proto.looks.panel);
  const kills = $derived(killsOf(system));
  const first = $derived(kills.slice(0, 10));
  const more = $derived(kills.length - first.length);
  let open = $state(false);
  const groups = $derived(
    [
      { name: "Last 15 min", from: 0, to: 15 },
      { name: "Last hour", from: 15, to: 60 },
      { name: "Earlier", from: 60, to: 180 },
    ]
      .map((g) => ({ ...g, kills: first.filter((k) => { const m = (clock.now - k.at) / 60_000; return m >= g.from && m < g.to; }) }))
      .filter((g) => g.kills.length > 0),
  );
</script>

{#snippet npc(k: Kill)}{#if k.npc}<span class="npc" title="Only NPCs took part">NPC</span>{/if}{/snippet}
{#snippet ship(k: Kill)}
  <a href={killUrl(k)} onclick={(e) => openLink(e, killUrl(k))} title="Open on zKillboard">{k.ship}</a>
{/snippet}
{#snippet rest()}
  {#if more > 0}
    <a class="more" href={systemUrl(system)} onclick={(e) => openLink(e, systemUrl(system))}>{more} more on zKillboard</a>
  {/if}
{/snippet}
{#snippet table()}
  <ul class="rows">
    {#each first as k (k.id)}
      <li><span class="ship">{@render ship(k)} {@render npc(k)}</span><span class="isk">{iskText(k.isk)}</span><span class="age {heat(k.at, clock.now)}">{shortAge(k.at, clock.now)}</span></li>
    {/each}
  </ul>
  {@render rest()}
{/snippet}

{#if proto.show}
  {#if look === "A" && spot === "below" && kills.length > 0}
    <section aria-label="Recent kills">
      <h3>Recent kills <small>{kills.length} in 3 h, from zKillboard</small></h3>
      {@render table()}
    </section>
  {:else if look === "B" && spot === "top"}
    <section class="box" aria-label="Recent kills">
      {#if kills.length === 0}
        <p class="none">No kills in 3 h <small>zKillboard</small></p>
      {:else}
        <button class="summary" aria-expanded={open} onclick={() => (open = !open)}>
          <span class="chev">{open ? "▾" : "▸"}</span>
          <b>{killsText(kills.length)}</b>
          <span class="latest">{kills[0].ship}, <span class={heat(kills[0].at, clock.now)}>{shortAge(kills[0].at, clock.now)} ago</span></span>
          <small>zKillboard</small>
        </button>
        {#if open}{@render table()}{/if}
      {/if}
    </section>
  {:else if look === "C" && spot === "top"}
    <section aria-label="Recent kills">
      <h3>Kills, last 3 hours <small>zKillboard</small></h3>
      <div class="line" aria-hidden="true">
        <i class="young"></i>
        {#each kills as k (k.id)}
          <i class="dot {heat(k.at, clock.now)}" class:hollow={k.npc} title="{k.ship}, {shortAge(k.at, clock.now)} ago"
            style:right="{((clock.now - k.at) / RECENT) * 100}%" style:--d="{5 + Math.min(9, Math.log10(k.isk + 1))}px"></i>
        {/each}
      </div>
      <div class="scale" aria-hidden="true"><span>3 h ago</span><span>now</span></div>
      {#if kills.length === 0}<p class="none">None</p>{/if}
      {#each groups as g (g.name)}
        <h4>{g.name}</h4>
        <p class="chips">
          {#each g.kills as k (k.id)}
            <span class="kill">{@render ship(k)} <small>{shortAge(k.at, clock.now)}, {iskText(k.isk)}</small> {@render npc(k)}</span>
          {/each}
        </p>
      {/each}
      {@render rest()}
    </section>
  {/if}
{/if}

<style>
  h3 { margin: 0 0 0.3rem; font-size: 0.9rem; }
  h4 { margin: 0.4rem 0 0.1rem; font-size: 0.7rem; color: var(--muted); text-transform: uppercase; letter-spacing: 0.04em; }
  small { color: var(--muted); font-weight: 400; font-size: 0.8rem; }
  a { color: var(--accent); }
  .hot { color: var(--danger); }
  .warm { color: var(--eol-4h); }
  .cold { color: var(--muted); }
  .rows { display: grid; grid-template-columns: minmax(0, 1fr) auto auto; gap: 0.2rem 0.75rem; margin: 0; padding: 0; list-style: none; font-size: 0.85rem; }
  .rows li { display: contents; }
  .isk, .age { text-align: right; font-variant-numeric: tabular-nums; white-space: nowrap; }
  .isk { color: var(--muted); }
  .npc { padding: 0 0.3em; border: 1px solid var(--border); border-radius: 3px; color: var(--muted); font-size: 0.7rem; }
  .more { display: inline-block; margin-top: 0.35rem; font-size: 0.85rem; }
  .none { margin: 0; color: var(--muted); font-size: 0.85rem; }
  .box { padding: 0.4rem 0.6rem; border: 1px solid var(--border); border-radius: 6px; }
  .summary { display: flex; flex-wrap: wrap; align-items: baseline; gap: 0.4rem; width: 100%; padding: 0; border: none; background: none; text-align: left; font-size: 0.9rem; }
  .summary .latest { flex: 1; }
  .box .rows { margin-top: 0.5rem; }
  .line { position: relative; height: 18px; margin-inline: 6px; border-bottom: 1px solid var(--border); }
  .young { position: absolute; right: 0; width: 8.33%; height: 100%; background: color-mix(in srgb, var(--danger) 15%, transparent); }
  .dot { position: absolute; bottom: 2px; width: var(--d); height: var(--d); margin-right: calc(var(--d) / -2); border: 2px solid currentColor; border-radius: 50%; background: currentColor; opacity: 0.85; }
  .dot.hollow { background: none; }
  .scale { display: flex; justify-content: space-between; color: var(--muted); font-size: 0.7rem; }
  .chips { display: flex; flex-wrap: wrap; gap: 0.15rem 0.9rem; margin: 0; font-size: 0.85rem; }
</style>
