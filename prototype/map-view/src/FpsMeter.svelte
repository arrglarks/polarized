<script>
  // Frames per second over the last second, plus the worst frame in that second.
  let fps = $state(0);
  let worst = $state(0);
  $effect(() => {
    let raf, last = performance.now(), frames = 0, start = last, w = 0;
    const loop = (t) => {
      frames++; w = Math.max(w, t - last); last = t;
      if (t - start >= 1000) { fps = Math.round((frames * 1000) / (t - start)); worst = Math.round(w); frames = 0; w = 0; start = t; }
      raf = requestAnimationFrame(loop);
    };
    raf = requestAnimationFrame(loop);
    return () => cancelAnimationFrame(raf);
  });
</script>
<span class:bad={fps < 45}>{fps} fps · worst frame {worst} ms</span>
<style>span { font-variant-numeric: tabular-nums; margin-left: 8px; } .bad { color: #f85149; }</style>
