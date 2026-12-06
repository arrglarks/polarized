<script>
  // PROTOTYPE (throwaway): four variants on one page, switched with ?variant=A..D.
  // ?n= sets how many systems the generated map has (25 is a realistic busy chain).
  import { makeMap, churn, CLASS_COLOURS, MASS_COLOURS, COLLAPSED_COLOUR } from './chain.js';
  import FlowView from './FlowView.svelte';
  import CyView from './CyView.svelte';
  import Switcher from './Switcher.svelte';
  import FpsMeter from './FpsMeter.svelte';

  const VARIANTS = {
    A: { name: 'Svelte Flow: full map', lib: 'flow', compact: false },
    B: { name: 'Cytoscape.js: full map', lib: 'cy', compact: false },
    C: { name: 'Svelte Flow: compact overlay', lib: 'flow', compact: true },
    D: { name: 'Cytoscape.js: compact overlay', lib: 'cy', compact: true },
  };
  const SIZES = [25, 100, 300, 1000];

  const params = new URLSearchParams(location.search);
  let variant = $state(VARIANTS[params.get('variant')] ? params.get('variant') : 'A');
  let n = $state(Number(params.get('n')) || 25);
  let map = $state.raw(makeMap(n));
  let relayout = $state(0);
  let tick = $state.raw(null);
  let churning = $state(false);
  let renderMs = $state(null);

  const v = $derived(VARIANTS[variant]);

  function setParam(k, val) {
    const p = new URLSearchParams(location.search);
    p.set(k, val);
    history.replaceState(null, '', `?${p}`);
  }
  function setVariant(k) { variant = k; renderMs = null; setParam('variant', k); }
  function setSize(size) { n = size; map = makeMap(size); renderMs = null; setParam('n', size); }

  $effect(() => {
    if (!churning) return;
    const t = setInterval(() => { tick = churn(map); }, 250);
    return () => clearInterval(t);
  });
</script>

<div class="toolbar">
  <strong>PROTOTYPE</strong>
  <span>systems:</span>
  {#each SIZES as s}
    <button class:on={n === s} onclick={() => setSize(s)}>{s}</button>
  {/each}
  <button onclick={() => relayout++}>auto-layout</button>
  <button class:on={churning} onclick={() => (churning = !churning)}>live updates (4/s)</button>
  <FpsMeter />
  <span>first render: {renderMs == null ? '…' : `${renderMs.toFixed(0)} ms`}</span>
</div>

<div class="legend">
  <div><span class="line" style="border-color:{MASS_COLOURS.stable}"></span>stable</div>
  <div><span class="line" style="border-color:{MASS_COLOURS.reduced}"></span>reduced</div>
  <div><span class="line" style="border-color:{MASS_COLOURS.critical}"></span>critical</div>
  <div><span class="line dash" style="border-color:{MASS_COLOURS.stable}"></span>EOL (dashed)</div>
  <div><span class="line dot" style="border-color:{COLLAPSED_COLOUR}"></span>collapsed</div>
  <div><span class="line thin" style="border-color:{MASS_COLOURS.stable}"></span>frigate only</div>
  <div class="classes">
    {#each Object.entries(CLASS_COLOURS) as [k, c]}<span style="color:{c}">{k}</span>{/each}
  </div>
</div>

{#if v.compact}
  <!-- Fake game background, so the compact view is judged as a translucent overlay window. -->
  <div class="game">
    <div class="overlay-window">
      {#key `${variant}-${n}`}
        {#if v.lib === 'flow'}
          <FlowView {map} compact {relayout} {tick} onrendered={(ms) => (renderMs = ms)} />
        {:else}
          <CyView {map} compact {relayout} {tick} onrendered={(ms) => (renderMs = ms)} />
        {/if}
      {/key}
    </div>
  </div>
{:else}
  <div class="stage">
    {#key `${variant}-${n}`}
      {#if v.lib === 'flow'}
        <FlowView {map} {relayout} {tick} onrendered={(ms) => (renderMs = ms)} />
      {:else}
        <CyView {map} {relayout} {tick} onrendered={(ms) => (renderMs = ms)} />
      {/if}
    {/key}
  </div>
{/if}

<Switcher variants={VARIANTS} current={variant} onchange={setVariant} />

<style>
  .toolbar {
    position: fixed; top: 0; left: 0; right: 0; height: 34px; z-index: 20;
    display: flex; gap: 6px; align-items: center; padding: 0 10px;
    background: #161b22; border-bottom: 1px solid #30363d;
  }
  .toolbar strong { color: #f0883e; margin-right: 8px; }
  button { background: #21262d; color: #c9d1d9; border: 1px solid #30363d; border-radius: 4px; padding: 2px 8px; cursor: pointer; }
  button.on { background: #1f6feb; border-color: #1f6feb; color: white; }
  .stage { position: fixed; inset: 60px 0 0 0; }
  .legend {
    position: fixed; left: 0; right: 0; top: 34px; height: 26px; z-index: 20; padding: 0 10px;
    display: flex; gap: 14px; align-items: center; background: #161b22; border-bottom: 1px solid #30363d;
  }
  .line { display: inline-block; width: 28px; margin-right: 6px; vertical-align: middle; border-top: 3px solid; }
  .line.dash { border-top-style: dashed; }
  .line.dot { border-top-style: dotted; }
  .line.thin { border-top-width: 1px; }
  .classes { display: flex; gap: 6px; font-weight: 600; margin-left: 10px; }
  .game {
    position: fixed; inset: 60px 0 0 0;
    background: radial-gradient(circle at 30% 40%, #3b2a4a, #10141c 60%), #10141c;
  }
  .game::before {
    content: 'pretend this is the EVE client'; position: absolute; left: 40px; top: 40px;
    color: #ffffff22; font-size: 28px; font-weight: 700;
  }
  .overlay-window {
    position: absolute; left: 40px; bottom: 80px; width: 480px; height: 340px;
    background: #0d1117aa; border: 1px solid #ffffff22; border-radius: 6px; overflow: hidden;
  }
</style>
