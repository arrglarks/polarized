<script lang="ts">
  // PROTOTYPE (#390): variants, what happens, and the state. Not part of the design.
  import { age, FEED_KINDS, land, move, proto, reset, setLook, SURFACE_KEYS, SURFACES, VARIANT_NAMES, VARIANTS, type FeedKind, type Variant } from "./kills.svelte";

  let open = $state(true);
  const current = $derived<Variant | null>(SURFACE_KEYS.every((s) => proto.looks[s] === proto.looks.card) ? proto.looks.card : null);
  function go(by: number) {
    const i = VARIANTS.indexOf(current ?? "A");
    setLook("all", VARIANTS[(i + by + VARIANTS.length) % VARIANTS.length]);
  }
  function key(e: KeyboardEvent) {
    const t = e.target as HTMLElement | null;
    if (t?.closest("input, textarea, select, [contenteditable], [role=separator]")) return;
    if (e.key === "ArrowLeft") go(-1);
    if (e.key === "ArrowRight") go(1);
  }
  $effect(() => {
    const n = proto.osNote?.n;
    if (n === undefined) return;
    const timer = setTimeout(() => (proto.osNote = null), 9000);
    return () => clearTimeout(timer);
  });
</script>

<svelte:window onkeydown={key} />

{#if proto.osNote}
  <button class="os" onclick={() => { proto.osNote = null; proto.focused = true; }} title="Prototype: a mock of the system's own notification">
    <span class="app">P</span>
    <span><b>{proto.osNote.title}</b>{#each proto.osNote.body as line, i (i)}<br />{line}{/each}</span>
  </button>
{/if}

<div class="bar">
  <button onclick={() => go(-1)} aria-label="Previous variant">←</button>
  <span>PROTOTYPE · {current ? `${current} (${VARIANT_NAMES[current]})` : "Your mix"}</span>
  <button onclick={() => go(1)} aria-label="Next variant">→</button>
  <button class="wide" onclick={() => (open = !open)}>{open ? "Hide" : "Show"} controls</button>
</div>

{#if open}
  <aside>
    <div>
    <h4>Mix the looks</h4>
    {#each SURFACE_KEYS as s (s)}
      <div class="mix">
        <span>{s === "os" ? "OS note" : s}</span>
        {#each VARIANTS as v (v)}<button class:on={proto.looks[s] === v} onclick={() => setLook(s, v)} title={SURFACES[s][v]}>{v}</button>{/each}
        <small>{SURFACES[s][proto.looks[s]]}</small>
      </div>
    {/each}
    </div>
    <div>
    <h4>Make something happen</h4>
    <div class="acts">
      <button onclick={() => land({ system: "J133614" })}>Kill, 1 jump</button>
      <button onclick={() => land({ system: "J104652", minutes: 6 })}>Kill, by Kesh</button>
      <button onclick={() => land({ system: "J164710", minutes: 1 })}>Kill in Arr's system</button>
      <button onclick={() => land({ system: "J133614" }, { system: "Tama", minutes: 5 }, { system: "J104652", minutes: 8 })}>3 systems at once</button>
      <button onclick={() => land({ system: "Rancer", minutes: 4 })}>In a folded system</button>
      <button onclick={() => land({ system: "Hek", npc: true })}>NPC-only (no warning)</button>
      <button onclick={() => move("J133614")}>Arr → J133614</button>
      <button onclick={() => move("J164710")}>Arr → J164710</button>
      <button onclick={() => age(5)}>5 min pass</button>
      <button onclick={reset}>Reset</button>
    </div>
    <label><input type="checkbox" checked={!proto.focused} onchange={(e) => (proto.focused = !e.currentTarget.checked)} /> Polarized is in the background (shows the OS note)</label>
    <label>Feed <select bind:value={proto.feed}>{#each Object.entries(FEED_KINDS) as [k, text] (k)}<option value={k as FeedKind}>{text}</option>{/each}</select></label>
    <p>Kills {proto.show ? "on" : "off"} · warnings {proto.warn ? `within ${proto.range}` : "off"} · sound {proto.sound ? "on" : "off"} · OS {proto.os ? "on" : "off"}</p>
    {#each proto.log as line, i (i)}<p class="log">{line}</p>{/each}
    </div>
  </aside>
{/if}

<style>
  .bar, aside { position: fixed; z-index: 9999; background: #ffd33d; color: #111; font: 500 12px system-ui; box-shadow: 0 4px 18px rgb(0 0 0 / 0.5); }
  .bar { top: 9px; left: 50%; transform: translateX(-50%); display: flex; align-items: center; gap: 10px; padding: 6px 10px; border-radius: 999px; font-weight: 600; white-space: nowrap; }
  .bar button { background: #111; color: #ffd33d; border: none; border-radius: 999px; width: 26px; height: 26px; padding: 0; }
  .bar .wide { width: auto; padding: 0 10px; }
  aside { z-index: 5; left: 12px; top: 104px; width: 610px; padding: 8px 12px; border-radius: 10px; display: grid; grid-template-columns: 1fr 1fr; gap: 14px; }
  aside > div { display: grid; align-content: start; gap: 4px; }
  h4 { margin: 4px 0 0; }
  p { margin: 0; }
  aside button { padding: 2px 6px; background: #fff3c0; color: #111; border-color: #b99400; font-size: 11px; }
  aside button.on { background: #111; color: #ffd33d; }
  aside select { color: #111; background: #fff3c0; }
  .mix { display: grid; grid-template-columns: 50px repeat(3, 22px) 1fr; gap: 3px; align-items: center; }
  .mix small { font-size: 10px; margin-left: 4px; }
  .acts { display: flex; flex-wrap: wrap; gap: 3px; }
  .log { font-size: 10px; opacity: 0.8; }
  .os { position: fixed; z-index: 10000; top: 10px; right: 10px; width: 340px; display: flex; gap: 10px; padding: 12px; text-align: left; border-radius: 14px; border: 1px solid #0003; background: #ececf0ee; color: #111; font: 13px system-ui; box-shadow: 0 8px 30px rgb(0 0 0 / 0.4); }
  .app { flex: none; display: grid; place-items: center; width: 34px; height: 34px; border-radius: 8px; background: #2878c8; color: #fff; font-weight: 800; }
</style>
