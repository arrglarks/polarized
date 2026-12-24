<script lang="ts">
  // PROTOTYPE (#390): nearby-kill warnings, in the map's notification stack.
  import { clock } from "../lib/clock.svelte";
  import { cards } from "./mock";
  import ClassTag from "../lib/ClassTag.svelte";
  import { dismiss, jumpsText, killsText, killUrl, openLink, proto, shortAge, showOnMap, warnings, type Warning } from "./kills.svelte";

  const look = $derived(proto.looks.notice);
  const list = $derived(warnings());
</script>

{#snippet zkill(w: Warning)}
  <a href={killUrl(w.latest)} onclick={(e) => openLink(e, killUrl(w.latest))}>zKillboard</a>
{/snippet}
{#snippet close(w: Warning)}
  <button class="icon" onclick={() => dismiss(w.system)} aria-label="Dismiss">×</button>
{/snippet}

{#if list.length > 0}
  {#if look === "A"}
    <ul class="a" aria-label="Nearby kills">
      {#each list as w (w.system)}
        <li>
          <div>
            <b>{killsText(w.kills.length)} in {w.name}</b>, {jumpsText(w.jumps, w.who)}. Latest: {w.latest.ship}, {shortAge(w.latest.at, clock.now)} ago.
            <div class="links"><button class="link" onclick={() => showOnMap(w.system)}>Show on map</button> {@render zkill(w)}</div>
          </div>
          {@render close(w)}
        </li>
      {/each}
    </ul>
  {:else if look === "B"}
    <ul class="b" aria-label="Nearby kills">
      {#each list as w (w.system)}
        <li style:--near={w.jumps <= 1 ? "var(--danger)" : "var(--eol-4h)"}>
          <button class="jumps" onclick={() => showOnMap(w.system)} title="Show {w.name} on the map">
            <b>{w.jumps}</b><span>{w.jumps === 1 ? "jump" : "jumps"}</span>
          </button>
          <div class="what">
            <div><button class="name" onclick={() => showOnMap(w.system)} title="Show on the map">{w.name}</button> <ClassTag cls={cards.get(w.system)!.class} /> <span class="muted">from {w.who}</span></div>
            <div class="muted"><a href={killUrl(w.latest)} onclick={(e) => openLink(e, killUrl(w.latest))} title="Open on zKillboard">{w.latest.ship}</a> {shortAge(w.latest.at, clock.now)} ago{#if w.kills.length > 1}, +{w.kills.length - 1} more{/if}</div>
          </div>
          {@render close(w)}
        </li>
      {/each}
    </ul>
  {:else}
    <section class="c" aria-label="Nearby kills">
      <header><b>Nearby kills</b><button class="link" onclick={() => list.forEach((w) => dismiss(w.system))}>Dismiss all</button></header>
      <ul>
        {#each list as w (w.system)}
          <li>
            <button class="link" onclick={() => showOnMap(w.system)} title="Show on the map">{w.name}</button>
            <span>{jumpsText(w.jumps, w.who)}</span>
            <span class="muted">{killsText(w.kills.length)}, {w.latest.ship} {shortAge(w.latest.at, clock.now)} ago · {@render zkill(w)}</span>
            {@render close(w)}
          </li>
        {/each}
      </ul>
    </section>
  {/if}
{/if}

<style>
  ul { display: grid; gap: 0.5rem; margin: 0; padding: 0; list-style: none; }
  a { color: var(--accent); }
  .muted { color: var(--muted); }

  .a { width: min(28rem, 100%); }
  .a li { display: flex; align-items: start; gap: 0.75rem; padding: 0.6rem 0.8rem; border: 1px solid var(--border); border-left: 4px solid var(--danger); border-radius: 6px; background: var(--surface); }
  .a li > div { flex: 1; }
  .links { display: flex; gap: 1rem; margin-top: 0.25rem; font-size: 0.9rem; }

  .b { width: min(20rem, 100%); }
  .b li { display: flex; align-items: center; gap: 0.7rem; padding-right: 0.3rem; border: 1px solid var(--near); border-radius: 8px; background: var(--surface); overflow: hidden; box-shadow: 0 4px 16px rgb(0 0 0 / 0.25); }
  .jumps { display: grid; justify-items: center; align-content: center; align-self: stretch; width: 3.4rem; padding: 0.4rem 0; border: none; border-radius: 0; background: var(--near); color: var(--accent-text); line-height: 1.05; }
  .jumps b { font-size: 1.5rem; }
  .jumps span { font-size: 0.7rem; }
  .what { flex: 1; min-width: 0; padding-block: 0.45rem; font-size: 0.9rem; }
  .name { padding: 0; border: none; background: none; font-weight: 700; }
  .name:hover { text-decoration: underline; }

  .c { width: min(27rem, 100%); padding: 0.55rem 0.8rem; border: 1px solid var(--danger); border-radius: 6px; background: var(--surface); box-shadow: 0 4px 16px rgb(0 0 0 / 0.25); font-size: 0.9rem; }
  .c header { display: flex; justify-content: space-between; margin-bottom: 0.3rem; }
  .c ul { gap: 0; }
  .c li { display: grid; grid-template-columns: 5.5rem 1fr auto; column-gap: 0.6rem; padding-block: 0.35rem; border-top: 1px solid var(--border); }
  .c li > .link { justify-self: start; }
  .c li > .muted { grid-column: 2; grid-row: 2; font-size: 0.85rem; }
  .c li > .icon { grid-column: 3; grid-row: 1; }
</style>
