// `npm run web:time -- webkit` or `-- chromium`: how many seconds the web
// takes on maps of 100 systems, for the PR of a change to the search (#688
// D35). WebKit is the Mac's own, through Swift. Chromium is the program
// $CHROMIUM names, or Chrome. Close what else keeps the computer busy first:
// it prints the load. $TIMED names a file to save every picture's time in.
import { spawn } from "node:child_process";
import { writeFileSync } from "node:fs";
import { mkdtemp, readFile, rm } from "node:fs/promises";
import { createServer } from "node:http";
import { loadavg, tmpdir } from "node:os";
import { extname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { build } from "vite";

const here = fileURLToPath(new URL(".", import.meta.url));
const root = join(here, "../../../../..");
const engine = process.argv[2];
const chromium = process.env.CHROMIUM ?? "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome";

const temporary = await mkdtemp(join(tmpdir(), "polarized-web-time-"));
const open = {
  webkit: (url) => spawn("swift", [join(here, "webkit.swift"), url], { stdio: ["ignore", "ignore", "inherit"] }),
  chromium: (url) =>
    spawn(
      chromium,
      [
        "--headless=new",
        `--user-data-dir=${join(temporary, "profile")}`,
        "--no-first-run",
        // Pages that nobody can see are slowed down otherwise.
        "--disable-renderer-backgrounding",
        "--disable-backgrounding-occluded-windows",
        url,
      ],
      { stdio: "ignore" },
    ),
}[engine];
if (!open) {
  console.error("Which browser: webkit or chromium?");
  process.exit(2);
}

// All 40 random maps of 100 systems, not only a PR's 4.
process.env.VITE_ALL_RANDOM_MAPS = "1";
const outDir = join(temporary, "dist");
await build({
  root,
  logLevel: "warn",
  build: { outDir, emptyOutDir: true, rolldownOptions: { input: join(here, "index.html") } },
});

const { app } = JSON.parse(await readFile(join(root, "../tauri.conf.json"), "utf8"));
const TYPES = { ".html": "text/html", ".js": "text/javascript", ".css": "text/css" };
const timed = [];
let finish;
const finished = new Promise((done) => (finish = done));
const server = createServer(async (request, response) => {
  if (request.method === "POST") {
    let body = "";
    for await (const chunk of request) body += chunk;
    response.end();
    const result = JSON.parse(body);
    if (!result.timed) return finish(result);
    timed.push(result.timed);
    if (process.env.TIMED) writeFileSync(process.env.TIMED, JSON.stringify(timed, null, 1));
    if (process.stderr.isTTY) process.stderr.write(`\r${timed.length} pictures timed`);
    return;
  }
  const file = join(outDir, new URL(request.url, "http://localhost").pathname);
  const bytes = await readFile(file).catch(() => null);
  response.writeHead(bytes ? 200 : 404, {
    "Content-Type": TYPES[extname(file)] ?? "application/octet-stream",
    // The app's own.
    "Content-Security-Policy": app.security.csp,
  });
  response.end(bytes);
});
await new Promise((done) => server.listen(0, "127.0.0.1", done));

const load = () => loadavg()[0].toFixed(1);
const before = load();
const page = "src/lib/web/bench/time/index.html";
const browser = open(`http://127.0.0.1:${server.address().port}/${page}`);
browser.on("error", (e) => finish({ error: e.message }));
browser.on("exit", (code) => finish({ error: `the browser ended with ${code}` }));
const result = await finished;
browser.removeAllListeners("exit");
const ended = new Promise((done) => browser.once("exit", done));
if (browser.kill()) await ended;
server.close();
server.closeAllConnections();
await rm(temporary, { recursive: true, force: true, maxRetries: 5 });
if (result.error) throw new Error(result.error);

if (process.stderr.isTTY) process.stderr.write("\n");
const seconds = (ms) => (ms / 1000).toFixed(2);
console.log(`${engine}, load ${before} at the start and ${load()} at the end`);
// The limits are for maps of 100 systems. Some of the random ones grow well beyond that.
const large = (t) => t.systems > 110;
for (const [title, belongs] of [
  ["A first drawing (2 s at most)", (t) => t.kind === "first" && !large(t)],
  ["A change (0.2 s on average, 1.5 s at most)", (t) => t.kind === "change" && !large(t)],
  ["A change around chains without a home (the same)", (t) => t.kind === "join" && !large(t)],
  ["All but 6 systems at once, while the map shows (1.5 s at most)", (t) => t.kind === "sync"],
  ["A tidy up (2 s at most, as a first drawing)", (t) => t.kind === "tidy" && !large(t)],
  ["A tidy up with a change made meanwhile (the same)", (t) => t.kind === "tidyBoth" && !large(t)],
  ["A first drawing of more than 110 systems (no limit)", (t) => t.kind === "first" && large(t)],
  ["A tidy up of more than 110 systems (no limit)", (t) => t.kind.startsWith("tidy") && large(t)],
  ["A change with more than 110 systems (no limit)", (t) => t.kind === "change" && large(t)],
  ["A change around chains without a home, with more than 110 systems (no limit)", (t) => t.kind === "join" && large(t)],
]) {
  const all = timed
    .filter(belongs)
    .map((t) => ({ ...t, best: Math.min(...t.took) }))
    .sort((p, q) => q.best - p.best);
  const mean = all.reduce((sum, t) => sum + t.best, 0) / all.length;
  const again = all.filter((t) => t.took.length > 1).length;
  console.log(`\n${title}: ${seconds(mean)} s on average, ${seconds(all[0].best)} s at most, of ${all.length}`);
  if (again > 0) console.log(`${again} took too long at first, and were measured again. The shortest counts.`);
  for (const t of all.slice(0, 3)) console.log(`- ${t.took.map(seconds).join(", ")} s, ${t.systems} systems: ${t.what}`);
}
