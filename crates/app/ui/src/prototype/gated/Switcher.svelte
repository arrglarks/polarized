<script lang="ts">
  // PROTOTYPE (#181): the floating variant switcher, plus buttons that make
  // the things happen that the real app learns from peers and ESI.
  import { proto, reset, runScenario, SCENARIOS, setVariant, VARIANTS } from "./state.svelte";

  const index = $derived(VARIANTS.findIndex((v) => v.key === proto.variant));
  const current = $derived(VARIANTS[index]);

  function step(by: number) {
    const n = VARIANTS.length;
    setVariant(VARIANTS[(index + by + n) % n].key);
  }

  function onkeydown(e: KeyboardEvent) {
    const t = e.target as HTMLElement | null;
    if (t && (t.tagName === "INPUT" || t.tagName === "TEXTAREA" || t.isContentEditable)) return;
    if (document.querySelector("dialog[open]")) return;
    if (e.key === "ArrowLeft") step(-1);
    if (e.key === "ArrowRight") step(1);
  }
</script>

<svelte:window {onkeydown} />

<div class="switcher">
  <div class="row">
    <button onclick={() => step(-1)} aria-label="Previous variant">←</button>
    <span class="label"><b>{current.key}</b> {current.name}</span>
    <button onclick={() => step(1)} aria-label="Next variant">→</button>
    <button onclick={reset}>Reset</button>
  </div>
  <div class="row">
    {#each SCENARIOS as s (s.key)}
      <button class:on={s.key === "esi" && proto.esiDown !== null} onclick={() => runScenario(s.key)}>
        {s.label}
      </button>
    {/each}
  </div>
</div>

<style>
  .switcher {
    position: fixed;
    left: 50%;
    bottom: 1rem;
    transform: translateX(-50%);
    z-index: 1000;
    display: grid;
    gap: 0.3rem;
    padding: 0.4rem 0.6rem;
    border-radius: 14px;
    background: #111;
    color: #fff;
    box-shadow: 0 6px 24px rgb(0 0 0 / 0.35);
    font-size: 0.8rem;
  }
  .row {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 0.35rem;
  }
  button {
    padding: 0.15rem 0.55rem;
    border: 1px solid #444;
    border-radius: 999px;
    background: #222;
    color: #fff;
    font-size: 0.8rem;
  }
  button.on {
    background: #a33;
  }
  .label {
    min-width: 24rem;
    text-align: center;
  }
</style>
