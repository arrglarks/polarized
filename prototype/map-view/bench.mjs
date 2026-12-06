// Screenshots every variant and measures first render, drag FPS and live-update FPS.
import { chromium } from 'playwright';
const out = process.argv[2];
const sizes = (process.argv[3] || '25').split(',').map(Number);
const browser = await chromium.launch({ executablePath: '/usr/bin/chromium' });
const page = await browser.newPage({ viewport: { width: 1400, height: 850 } });
page.on('pageerror', (e) => console.log('PAGEERROR', e.message));
page.on('console', (m) => m.type() === 'error' && console.log('CONSOLE', m.text()));

const fpsProbe = () =>
  new Promise((res) => {
    let frames = 0, worst = 0, last = performance.now();
    const start = last;
    const loop = (t) => {
      frames++; worst = Math.max(worst, t - last); last = t;
      if (t - start < 2000) requestAnimationFrame(loop);
      else res({ fps: Math.round((frames * 1000) / (t - start)), worst: Math.round(worst) });
    };
    requestAnimationFrame(loop);
  });

for (const n of sizes) {
  for (const v of ['A', 'B', 'C', 'D']) {
    await page.goto(`http://127.0.0.1:4173/?variant=${v}&n=${n}`);
    await page.waitForFunction(() => /first render: \d/.test(document.body.innerText), null, { timeout: 30000 });
    await page.waitForTimeout(300);
    const first = (await page.innerText('.toolbar')).match(/first render: (\d+)/)[1];
    if (n === sizes[0]) await page.screenshot({ path: `${out}/${v}-${n}.png` });

    // Drag: grab near the home system's position (left-middle area) and move around.
    const box = v === 'A' || v === 'B' ? { x: 200, y: 450 } : { x: 120, y: 600 };
    const probe = page.evaluate(fpsProbe);
    await page.mouse.move(box.x, box.y);
    await page.mouse.down();
    for (let i = 0; i < 60; i++) await page.mouse.move(box.x + i * 5, box.y + Math.sin(i / 5) * 60);
    await page.mouse.up();
    const drag = await probe;

    await page.click('text=live updates');
    const live = await page.evaluate(fpsProbe);
    await page.click('text=live updates');
    console.log(`n=${n} ${v}: first render ${first} ms | pan/drag ${drag.fps} fps (worst ${drag.worst} ms) | live updates ${live.fps} fps (worst ${live.worst} ms)`);
  }
}
await browser.close();
