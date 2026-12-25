// Starts tauri-driver, which starts WebKitWebDriver and passes requests on to
// it. Each listens on a port of its own, picked here. Something else can take
// a picked port before they open it (#515), so a start that fails on its
// ports is tried again on new ones.

import { execFile } from "node:child_process";
import { createServer } from "node:net";
import { sleep, start, stop } from "./processes.js";

const TAURI_DRIVER = process.env.TAURI_DRIVER ?? "tauri-driver";
const ATTEMPTS = 3;
const PATIENCE = 15000;

/** Two free ports, both held until both are picked, so they always differ. */
export async function freePorts() {
  const servers = [createServer(), createServer()];
  const ports = [];
  for (const server of servers) {
    await new Promise((done, fail) => {
      server.once("error", fail);
      server.listen(0, "127.0.0.1", done);
    });
    ports.push(server.address().port);
  }
  await Promise.all(servers.map((server) => new Promise((done) => server.close(done))));
  return ports;
}

/**
 * Starts tauri-driver with `env` and waits until it and its WebKitWebDriver
 * answer. Returns its `port`, for `stopDriver` with the rest. The tests of
 * this file pass their own `command` and `pickPorts`.
 */
export async function startDriver(env, { command = TAURI_DRIVER, pickPorts = freePorts } = {}) {
  const failures = [];
  while (failures.length < ATTEMPTS) {
    const [port, nativePort] = await pickPorts();
    const child = start(command, ["--port", String(port), "--native-port", String(nativePort)], {
      stdio: ["ignore", "pipe", "pipe"],
      env,
    });
    const driver = { child, port, nativePort };
    const waiting = new AbortController();
    const failure = await Promise.race([startFailure(child, waiting.signal), noAnswer(port, waiting.signal)]);
    waiting.abort();
    if (failure === null) return driver;

    await stopDriver(driver);
    if (child.startError) {
      throw new Error(
        `couldn't start ${command} (${child.startError.message}); put ~/.cargo/bin on PATH or set TAURI_DRIVER`,
      );
    }
    failures.push(`on ports ${port} and ${nativePort}: ${failure.reason}`);
    if (!failure.retry) break;
    console.warn(`tauri-driver didn't start ${failures.at(-1)}`);
  }
  throw new Error(`tauri-driver didn't start\n${failures.join("\n")}`);
}

/** Stops tauri-driver and its WebKitWebDriver. */
export async function stopDriver({ child, nativePort }) {
  await stop(child);
  // tauri-driver ends its WebKitWebDriver when it is told to stop, but not
  // when it exits by itself because its own port is taken. A WebKitWebDriver
  // left behind holds the test runner's stderr open, and `npm test` never
  // exits.
  const native = `^[^ ]*WebKitWebDriver --port=${nativePort} `;
  const deadline = Date.now() + 3000;
  while (await succeeds("pkill", ["-KILL", "-f", native])) {
    if (Date.now() > deadline) throw new Error(`WebKitWebDriver on port ${nativePort} didn't exit`);
    await sleep(20);
  }
}

function succeeds(command, args) {
  return new Promise((done) => execFile(command, args, (error) => done(!error)));
}

/**
 * Resolves once `child`, a tauri-driver, can't start any more; never if it
 * can. Its exit alone doesn't tell: with WebKitWebDriver's port taken, only
 * WebKitWebDriver exits, and tauri-driver runs on without it. After `stopped`
 * it only passes on what the driver and the app print.
 */
function startFailure(child, stopped) {
  return new Promise((done) => {
    let output = "";
    stopped.addEventListener("abort", () => (output = null));
    // The app's stderr comes this way too, for as long as it runs.
    child.stderr.on("data", (chunk) => {
      process.stderr.write(chunk);
      if (output === null) return;
      output += chunk;
      const fatal = /^(FATAL: .*)\n/m.exec(output);
      if (fatal) finish(fatal[1]);
    });
    // tauri-driver's own; it says there that its port is taken.
    child.stdout.on("data", (chunk) => {
      if (output !== null) output += chunk;
    });
    const finish = (reason) => {
      output = null;
      done({ reason, retry: true });
    };
    child.once("error", (error) => finish(error.message));
    child.once("exit", async (code, signal) => {
      // What it printed last can arrive after its exit.
      if (!child.stdout.closed) await new Promise((closed) => child.stdout.once("close", closed));
      if (output !== null) finish(`it exited with ${signal ?? code}: ${output.trim()}`);
    });
  });
}

/** Null once the driver on `port` answers, or the failure if it takes too long. */
async function noAnswer(port, stopped) {
  const signal = AbortSignal.any([stopped, AbortSignal.timeout(PATIENCE)]);
  while (!signal.aborted) {
    try {
      const response = await fetch(`http://127.0.0.1:${port}/status`, { signal });
      if (response.ok) return null;
    } catch {
      // Not listening yet.
    }
    await sleep(100);
  }
  return { reason: `no answer within ${PATIENCE / 1000} s`, retry: false };
}
