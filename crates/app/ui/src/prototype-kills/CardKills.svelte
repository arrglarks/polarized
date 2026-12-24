<script lang="ts">
  // PROTOTYPE (#390): recent kills on a system card, or a folded group's total.
  import { clock } from "../lib/clock.svelte";
  import { heat, killsOf, killsText, proto, shortAge, tinyAge } from "./kills.svelte";
  import Skull from "./Skull.svelte";

  let { systems, spot }: { systems: number[]; spot: "edge" | "strip" | "name" } = $props();
  const look = $derived(proto.looks.card);
  const kills = $derived(killsOf(...systems));
  const here = $derived({ A: "edge", B: "strip", C: "name" }[look] === spot);
  const title = $derived(kills[0] ? `${killsText(kills.length)} in the last 3 hours, the latest ${shortAge(kills[0].at, clock.now)} ago (zKillboard)` : "");
</script>

{#if here && kills.length > 0}
  {@const h = heat(kills[0].at, clock.now)}
  {#if look === "A"}
    <div class="tab {h}" {title}><Skull /> {kills.length} · {tinyAge(kills[0].at, clock.now)}</div>
  {:else if look === "B"}
    <div class="strip {h}" {title}><b>{kills.length}</b><span>{tinyAge(kills[0].at, clock.now)}</span></div>
  {:else}
    <span class="inline {h}" {title}><Skull />{kills.length} <small>{tinyAge(kills[0].at, clock.now)}</small></span>
  {/if}
{/if}

<style>
  .hot { --heat: var(--danger); }
  .warm { --heat: var(--eol-4h); }
  .cold { --heat: var(--muted); }

  .tab {
    position: absolute;
    right: 8px;
    bottom: -9px;
    padding: 0 6px;
    border: 1px solid var(--heat);
    border-radius: 999px;
    background: var(--surface);
    color: var(--heat);
    font-size: 11px;
    font-weight: 600;
    line-height: 16px;
    white-space: nowrap;
  }
  .tab.hot { background: var(--danger); color: var(--accent-text); }

  .strip {
    flex: none;
    width: 34px;
    display: grid;
    align-content: center;
    justify-items: center;
    border-left: 1px solid var(--border);
    background: color-mix(in srgb, var(--heat) 18%, var(--surface));
    color: var(--heat);
    line-height: 1.15;
  }
  .strip b { font-size: 15px; }
  .strip span { font-size: 10px; }

  .inline { float: right; margin-left: 4px; color: var(--heat); font-weight: 700; font-size: 11px; line-height: 16px; }
  .inline small { font-size: 10px; font-weight: 400; }
</style>
