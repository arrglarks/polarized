<script lang="ts">
  // PROTOTYPE (#251) variant switcher: ← / → cycle, kept in ?variant=.
  let {
    variants,
    current,
    onChange,
  }: {
    variants: { key: string; name: string }[];
    current: string;
    onChange: (key: string) => void;
  } = $props();

  const index = $derived(Math.max(0, variants.findIndex((v) => v.key === current)));
  const step = (d: number) =>
    onChange(variants[(index + d + variants.length) % variants.length].key);

  function onkeydown(e: KeyboardEvent) {
    const t = e.target as HTMLElement;
    if (t.closest("input, textarea, select, [contenteditable]")) return;
    if (e.key === "ArrowLeft") step(-1);
    if (e.key === "ArrowRight") step(1);
  }
</script>

<svelte:window {onkeydown} />

{#if import.meta.env.DEV}
  <div class="switcher">
    <button onclick={() => step(-1)} aria-label="Previous variant">←</button>
    <span>{variants[index].key} ({variants[index].name})</span>
    <button onclick={() => step(1)} aria-label="Next variant">→</button>
  </div>
{/if}

<style>
  .switcher {
    position: fixed;
    bottom: 16px;
    left: 50%;
    transform: translateX(-50%);
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 6px 10px;
    border-radius: 999px;
    background: #ff2d8a;
    color: white;
    font-weight: 700;
    box-shadow: 0 4px 16px rgb(0 0 0 / 0.35);
    z-index: 100;
  }
  button {
    border: none;
    background: rgb(255 255 255 / 0.2);
    color: white;
    border-radius: 999px;
    padding: 2px 10px;
    font-size: 1rem;
    cursor: pointer;
  }
</style>
