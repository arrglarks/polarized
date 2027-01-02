<script lang="ts">
  // PROTOTYPE, throwaway. Where the tree shows the signature that leads into a
  // known system (#805): four places in the real map view, by `?variant=`.
  // The bar at the top has the choices that are still open.
  import { treeDirection } from "../lib/arrangement";
  import MapView from "../lib/MapView.svelte";
  import { activate, jump, reset, shown } from "./fakeMap.svelte";
  import { params, setParam, stepVariant, VARIANTS } from "./params.svelte";

  const name = $derived(VARIANTS.find((v) => v.key === params.variant)!.name);
  const view = $derived(shown.maps[params.map]);
  $effect.pre(() => activate(params.map));

  function keydown(e: KeyboardEvent) {
    const typing = (e.target as Element).closest?.("input, textarea, select, [contenteditable], [role=separator], .svelte-flow__node");
    if (typing || e.defaultPrevented) return;
    if (e.key === "ArrowLeft") stepVariant(-1);
    if (e.key === "ArrowRight") stepVariant(1);
  }
</script>

<svelte:window onkeydown={keydown} />

{#snippet choice(label: string, key: "map" | "length" | "alike" | "loops" | "back" | "labels", options: [string, string][], off = false)}
  <label class:off>
    {label}
    <select value={params[key]} onchange={(e) => setParam(key, e.currentTarget.value as never)}>
      {#each options as [value, text] (value)}<option {value}>{text}</option>{/each}
    </select>
  </label>
{/snippet}

<div class="page">
  <div class="try">
    <b>Prototype #805</b>
    {@render choice("Map", "map", [["small", "Small chain"], ["real", "63 systems, two hubs"], ["loops", "100 systems, eight loops"]])}
    <label>
      Tree
      <select value={treeDirection.value} onchange={(e) => treeDirection.pick(e.currentTarget.value as typeof treeDirection.value)}>
        <option value="left-to-right">Left to right</option>
        <option value="top-to-bottom">Top to bottom</option>
      </select>
    </label>
    {@render choice("Sig ID", "length", [["short", "ABC"], ["full", "ABC-123"]])}
    {@render choice("Same letters twice", "alike", [["full", "ABC-123"], ["short", "ABC"]], params.length === "full")}
    {@render choice("Loop lines", "loops", [["none", "no signature"], ["one", "one end's"], ["both", "both ends'"]])}
    {@render choice("Line labels", "labels", [["short", "XL · 3h · <50%"], ["long", "XL · EOL · 3h 07m · reduced"]], params.variant === "today")}
    {@render choice("Way back", "back", [["no", "hidden"], ["yes", "shown"]])}
    <button onclick={() => jump(params.map)} disabled={view.unknowns.length === 0}>Jump into an unknown system</button>
    <button onclick={() => reset(params.map)}>Reset</button>
  </div>
  <div class="map">
    {#key params.map}
      <MapView {view} eveScout={{ kind: "Fresh", fetched_at: Date.now() }} onError={console.error} />
    {/key}
  </div>
</div>

{#if import.meta.env.DEV}
  <div class="switcher-bar">
    <button onclick={() => stepVariant(-1)} aria-label="Previous variant">←</button>
    <span>{params.variant === "today" ? "" : `${params.variant}: `}{name}</span>
    <button onclick={() => stepVariant(1)} aria-label="Next variant">→</button>
  </div>
{/if}

<style>
  .page {
    display: grid;
    grid-template-rows: auto minmax(0, 1fr);
    height: 100vh;
  }

  .map {
    min-height: 0;
  }

  .try {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px 14px;
    padding: 8px 12px;
    border-bottom: 2px dashed var(--border);
    font-size: 13px;
  }

  .try label {
    display: flex;
    align-items: center;
    gap: 5px;
  }

  .off {
    opacity: 0.4;
  }

  .switcher-bar {
    position: fixed;
    bottom: 20px;
    left: 50%;
    translate: -50%;
    z-index: 20;
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 5px 8px;
    border-radius: 999px;
    background: #111;
    box-shadow: 0 4px 16px rgb(0 0 0 / 0.4);
    color: #fff;
    font-size: 15px;
  }

  .switcher-bar button {
    border: none;
    border-radius: 999px;
    background: #333;
    color: #fff;
  }

  .switcher-bar span {
    min-width: 230px;
    text-align: center;
  }
</style>
