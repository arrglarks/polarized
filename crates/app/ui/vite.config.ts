import { defineConfig } from "vitest/config";
import { svelte } from "@sveltejs/vite-plugin-svelte";

// https://v2.tauri.app/start/frontend/vite/
export default defineConfig({
  plugins: [svelte()],
  clearScreen: false,
  server: {
    port: 5173,
    strictPort: true,
    watch: { ignored: ["**/target/**"] },
  },
  envPrefix: ["VITE_", "TAURI_ENV_"],
  build: {
    target: "safari16",
    // Never inline small assets as data: URLs: the CSP (`default-src 'self'`)
    // blocks data: images, so an inlined icon shows as a broken image (#267).
    assetsInlineLimit: 0,
  },
  test: {
    include: ["src/**/*.test.ts"],
    // Vitest blanks CSS by default; `styles.test.ts` reads app.css as text.
    css: { include: [/app\.css/] },
    // Vitest would leave a core free, but CI needs them all for the web's random maps (#717).
    maxWorkers: "100%",
  },
});
