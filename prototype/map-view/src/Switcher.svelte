<script>
  // PROTOTYPE switcher: ← / → (or the arrows) cycle variants; URL keeps ?variant=.
  let { variants, current, onchange } = $props();
  const keys = Object.keys(variants);
  const step = (d) => onchange(keys[(keys.indexOf(current) + d + keys.length) % keys.length]);
  function onkeydown(e) {
    if (e.target.closest?.('input, textarea, [contenteditable]')) return;
    if (e.key === 'ArrowLeft') step(-1);
    if (e.key === 'ArrowRight') step(1);
  }
</script>

<svelte:window {onkeydown} />
<div class="bar">
  <button onclick={() => step(-1)}>←</button>
  <span>{current} ({variants[current].name})</span>
  <button onclick={() => step(1)}>→</button>
</div>

<style>
  .bar {
    position: fixed; bottom: 16px; left: 50%; transform: translateX(-50%); z-index: 50;
    display: flex; align-items: center; gap: 10px; padding: 6px 10px;
    background: #f0f6fc; color: #0d1117; border-radius: 999px; box-shadow: 0 4px 16px #000a;
    font-weight: 600;
  }
  button { border: none; background: #0d1117; color: white; border-radius: 999px; width: 28px; height: 28px; cursor: pointer; }
</style>
