<script lang="ts">
  // PROTOTYPE (#227): flips between variants. Reloads, since the variant is
  // read once at start.
  import { VARIANTS, VARIANT_NAMES, variant } from "./eveScout";

  function go(by: number) {
    const i = (VARIANTS.indexOf(variant) + by + VARIANTS.length) % VARIANTS.length;
    const url = new URL(location.href);
    url.searchParams.set("variant", VARIANTS[i]);
    location.replace(url);
  }

  function key(e: KeyboardEvent) {
    const t = e.target as HTMLElement | null;
    if (t?.closest("input, textarea, select, [contenteditable]")) return;
    if (e.key === "ArrowLeft") go(-1);
    if (e.key === "ArrowRight") go(1);
  }
</script>

<svelte:window onkeydown={key} />

<div class="bar">
  <button onclick={() => go(-1)} aria-label="Previous variant">←</button>
  <span>PROTOTYPE · {variant} ({VARIANT_NAMES[variant]})</span>
  <button onclick={() => go(1)} aria-label="Next variant">→</button>
</div>

<style>
  .bar {
    position: fixed;
    bottom: 14px;
    left: 50%;
    transform: translateX(-50%);
    z-index: 9999;
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 6px 10px;
    background: #ffd33d;
    color: #111;
    border-radius: 999px;
    font: 600 12px system-ui;
    box-shadow: 0 4px 18px rgba(0, 0, 0, 0.5);
  }
  button {
    background: #111;
    color: #ffd33d;
    border: none;
    border-radius: 999px;
    width: 26px;
    height: 26px;
    cursor: pointer;
  }
</style>
