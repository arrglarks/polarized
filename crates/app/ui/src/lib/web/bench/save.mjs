// `npm run web:save`: saves where the web puts the test maps' cards, and
// prints the averages for the PR. Only when places are meant to change.
import { mkdir, writeFile } from "node:fs/promises";
import { fileURLToPath } from "node:url";
import { createServer } from "vite";

const here = new URL(".", import.meta.url);
const server = await createServer({
  root: fileURLToPath(new URL("../../../..", here)),
  server: { middlewareMode: true, hmr: false, ws: false, watch: null },
  appType: "custom",
  logLevel: "error",
  optimizeDeps: { noDiscovery: true },
  ssr: { noExternal: ["@xyflow/svelte"] },
});
try {
  const { places } = await server.ssrLoadModule("/src/lib/web/bench/places.ts");
  const { files, averages } = places();
  await mkdir(new URL("places/", here), { recursive: true });
  for (const [name, text] of files) await writeFile(new URL(`places/${name}.txt`, here), text);
  console.log(averages);
} finally {
  await server.close();
}
