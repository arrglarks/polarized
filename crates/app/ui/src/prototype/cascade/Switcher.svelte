<script lang="ts">
  // PROTOTYPE (#67): the floating variant switcher, plus the two things
  // the prototype needs you to do that the real app gets from the game.
  import { invoke } from "@tauri-apps/api/core";
  import { proto, setVariant, VARIANTS } from "./state.svelte";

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
  <button onclick={() => step(-1)} aria-label="Previous variant">←</button>
  <span class="label"><b>{current.key}</b> {current.name}</span>
  <button onclick={() => step(1)} aria-label="Next variant">→</button>
  <span class="sep"></span>
  <button onclick={() => invoke("prototype_paste")} title="Paste a scan into the selected system that lacks ABC-123, DEF-111 and KLM-456">
    Paste a scan
  </button>
  <button onclick={() => invoke("prototype_reset").then(() => setVariant(proto.variant))}>Reset map</button>
</div>

<style>
  .switcher {
    position: fixed;
    left: 50%;
    bottom: 1rem;
    transform: translateX(-50%);
    z-index: 1000;
    display: flex;
    align-items: center;
    gap: 0.4rem;
    padding: 0.35rem 0.5rem;
    border-radius: 999px;
    background: #111;
    color: #fff;
    box-shadow: 0 6px 24px rgb(0 0 0 / 0.35);
    font-size: 0.85rem;
  }
  button {
    padding: 0.2rem 0.6rem;
    border: 1px solid #444;
    border-radius: 999px;
    background: #222;
    color: #fff;
  }
  .label {
    min-width: 17rem;
    text-align: center;
  }
  .sep {
    width: 1px;
    height: 1.2rem;
    background: #444;
  }
</style>
