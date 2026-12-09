<script lang="ts">
  // PROTOTYPE: floating variant switcher. Dev builds only.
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
  function step(d: number) {
    const next = variants[(index + d + variants.length) % variants.length];
    onChange(next.key);
  }
  function onkeydown(e: KeyboardEvent) {
    const t = e.target as HTMLElement | null;
    if (t && (t.tagName === "INPUT" || t.tagName === "TEXTAREA" || t.isContentEditable)) return;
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
    z-index: 1000;
    display: flex;
    gap: 12px;
    align-items: center;
    padding: 6px 14px;
    border-radius: 999px;
    background: #ff2fa0;
    color: #fff;
    font-weight: 700;
    box-shadow: 0 4px 16px rgba(0, 0, 0, 0.35);
  }
  button {
    all: unset;
    cursor: pointer;
    padding: 0 6px;
    font-size: 1.1rem;
  }
</style>
