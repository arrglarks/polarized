// Runs the real app for one test: a fresh data directory, a fake EVE SSO
// and ESI (`examples/fake_eve.rs`), a local test network instead of Tor
// (`--e2e-network`, never the real Tor network), and a tauri-driver in front
// of WebKitWebDriver. Build first with `npm run build`. `sharedTest` runs two
// apps on one test network, each with its own data directory and driver.
//
// `npm test` runs everything on a private D-Bus session bus
// (`dbus-run-session`) under Xvfb. Without it the app finds the machine's
// session bus, if there is one, through $XDG_RUNTIME_DIR/bus. On GitHub's
// ubuntu-26.04 image 20261214 that bus lists the desktop portal, but asking
// it to start never answers: GTK waits out a 25 s D-Bus timeout, then 5 s
// more, at every app launch (#309). The app needs no bus in e2e: its
// keychain is in memory.

import { execFile, spawn } from "node:child_process";
import { chmodSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { createServer } from "node:net";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { createInterface } from "node:readline";
import { fileURLToPath } from "node:url";
import { test } from "node:test";
import { remote } from "webdriverio";
import { FakeGitHub } from "./github.js";
import { FakeZkillboard } from "./zkillboard.js";

const here = dirname(fileURLToPath(import.meta.url));
const repo = resolve(here, "../..");
const target = process.env.CARGO_TARGET_DIR ?? join(repo, "target");

/** The debug app, built with the `e2e` feature by `npm run build`. */
export const APP = join(target, "debug", "polarized");
const FAKE_EVE = join(target, "debug", "examples", "fake_eve");
const SET_CLIPBOARD = join(target, "debug", "examples", "set_clipboard");
const GET_CLIPBOARD = join(target, "debug", "examples", "get_clipboard");
const TAURI_DRIVER = process.env.TAURI_DRIVER ?? "tauri-driver";

/** Where screenshots go. */
export const SHOTS = resolve(process.env.E2E_SCREENSHOTS ?? join(here, "..", "screenshots"));

for (const binary of [APP, FAKE_EVE, SET_CLIPBOARD, GET_CLIPBOARD]) {
  if (!existsSync(binary)) {
    throw new Error(`${binary} is missing: run \`npm run build\` in e2e/ first`);
  }
}

/** Every process started, so none outlives the test run. */
const children = new Set();
process.on("exit", () => {
  for (const child of children) child.kill("SIGKILL");
});

function start(command, args, options = {}) {
  const child = spawn(command, args, { stdio: ["pipe", "pipe", "inherit"], ...options });
  children.add(child);
  child.on("exit", () => children.delete(child));
  // A program that can't be started (say, not on PATH) never exits; keep
  // the error so waiting for it fails instead of hanging.
  child.on("error", (error) => {
    child.startError = error;
    children.delete(child);
  });
  return child;
}

async function stop(child) {
  if (child.startError || child.exitCode !== null || child.signalCode !== null) return;
  const exited = new Promise((done) => child.once("exit", done));
  child.kill("SIGTERM");
  const timeout = setTimeout(() => child.kill("SIGKILL"), 3000);
  await exited;
  clearTimeout(timeout);
}

/** The first line `child` prints. */
function firstLine(child) {
  return new Promise((done, fail) => {
    const lines = createInterface({ input: child.stdout });
    lines.once("line", (line) => {
      lines.close();
      done(line.trim());
    });
    child.once("exit", (code) => fail(new Error(`exited with ${code} before printing`)));
  });
}

async function freePort() {
  const server = createServer();
  await new Promise((done) => server.listen(0, "127.0.0.1", done));
  const { port } = server.address();
  await new Promise((done) => server.close(done));
  return port;
}

const sleep = (ms) => new Promise((done) => setTimeout(done, ms));

async function waitForDriver(port, driver) {
  const deadline = Date.now() + 15000;
  while (Date.now() < deadline) {
    if (driver.startError) {
      throw new Error(
        `couldn't start ${TAURI_DRIVER} (${driver.startError.message}); put ~/.cargo/bin on PATH or set TAURI_DRIVER`,
      );
    }
    try {
      const response = await fetch(`http://127.0.0.1:${port}/status`);
      if (response.ok) return;
    } catch {
      // Not listening yet.
    }
    await sleep(100);
  }
  throw new Error("tauri-driver didn't start");
}

/** The running fakes on each test network directory, for fan-out. */
const fakesOn = new Map();

/**
 * The fake EVE SSO and ESI, steered over HTTP. Each app has its own; what
 * ESI says about who is where (affiliations and names) is set on every fake
 * on the same test network, so its members agree.
 */
export class FakeEve {
  /** Starts a fake for an app on test network directory `network`. */
  static async start(network) {
    const child = start(FAKE_EVE, []);
    const eve = new FakeEve(child, await firstLine(child), network);
    if (!fakesOn.has(network)) fakesOn.set(network, new Set());
    fakesOn.get(network).add(eve);
    return eve;
  }

  constructor(child, url, network) {
    this.child = child;
    this.url = url;
    this.network = network;
  }

  /** Every running fake on this one's test network, this one included. */
  #everyFake() {
    return [...(fakesOn.get(this.network) ?? [this])];
  }

  async #post(path, form) {
    const response = await fetch(new URL(path, this.url), {
      method: "POST",
      body: new URLSearchParams(Object.entries(form).map(([k, v]) => [k, String(v)])),
    });
    if (!response.ok) throw new Error(`${path}: ${response.status} ${await response.text()}`);
  }

  /** The next login logs in this character. */
  willLogIn(id, name) {
    return this.#post("fake/will-log-in", { id, name });
  }

  /** ESI reports the character online, in space in `system`. */
  putCharacter(id, system) {
    return this.#post("fake/character", { id, system });
  }

  /**
   * Every fake on the test network reports the character in `corporation`
   * (and `alliance`, if given). A character never put anywhere is an
   * invalid ID to ESI.
   */
  setAffiliation(id, corporation, alliance = null) {
    const form = alliance === null ? { id, corporation } : { id, corporation, alliance };
    return Promise.all(this.#everyFake().map((eve) => eve.#post("fake/affiliation", form)));
  }

  /**
   * Every fake on the test network knows `id` by `name`, as a `category`
   * ("character", "corporation" or "alliance"). Several IDs may share a
   * name.
   */
  setName(id, category, name) {
    return Promise.all(
      this.#everyFake().map((eve) => eve.#post("fake/name", { id, category, name })),
    );
  }

  /** This fake revokes the character's gate login; its tracking login stays. */
  revokeGate(id) {
    return this.#post("fake/revoke-gate", { id });
  }

  /**
   * Access tokens this fake issues from now live `secs`. Under a minute, a
   * gated map renews its gate tokens within seconds.
   */
  setAccessTokenLifetime(secs) {
    return this.#post("fake/access-lifetime", { secs });
  }

  /** This fake alone answers its public ESI routes with 503 while `down`. */
  setPublicDown(down) {
    return this.#post("fake/public-down", { down });
  }

  stop() {
    fakesOn.get(this.network)?.delete(this);
    if (fakesOn.get(this.network)?.size === 0) fakesOn.delete(this.network);
    return stop(this.child);
  }
}

/**
 * One test's app. `open()` starts it; `restart()` quits it and starts it
 * again on the same data directory.
 */
export class Harness {
  /**
   * Starts the fake EVE and tauri-driver; call `open()` next. Apps given the
   * same `network` directory can share maps; by default each has its own.
   * `recheckAfter` (seconds) makes gated maps re-check that often instead
   * of hourly. `release` publishes a release with that tag on a fake GitHub,
   * `harness.github`, which the app then checks for new versions as it
   * starts; without it the check reaches nothing. `zkillboard`, a
   * `FakeZkillboard` that apps can share, is where the app reads kills;
   * without it the feed isn't reached. The caller stops it.
   */
  static async start(name, network = null, { recheckAfter = null, release = null, zkillboard = null } = {}) {
    const dataDir = mkdtempSync(join(tmpdir(), "polarized-e2e-"));
    const ownNetwork = network === null;
    network ??= mkdtempSync(join(tmpdir(), "polarized-e2e-net-"));
    const eve = await FakeEve.start(network);
    const port = await freePort();
    const nativePort = await freePort();
    // The app's "default browser" ($BROWSER, which the opener crate obeys on
    // Linux): a script that writes down each URL instead of opening it.
    const opened = `${dataDir}-opened.txt`;
    const recorder = `${opened}.sh`;
    writeFileSync(recorder, `#!/bin/sh\nprintf '%s\\n' "$1" >> '${opened}'\n`);
    chmodSync(recorder, 0o755);
    const driver = start(TAURI_DRIVER, ["--port", String(port), "--native-port", String(nativePort)], {
      stdio: ["ignore", "ignore", "inherit"],
      env: { ...process.env, BROWSER: recorder },
    });
    try {
      await waitForDriver(port, driver);
    } catch (e) {
      // Nothing else will stop these, and they'd keep the run alive.
      await Promise.all([stop(driver), eve.stop()]);
      throw e;
    }
    const harness = new Harness(name, dataDir, eve, driver, port, network, ownNetwork, recheckAfter);
    if (release !== null) harness.github = await FakeGitHub.start(release);
    harness.zkillboard = zkillboard;
    harness.opened = opened;
    harness.recorder = recorder;
    return harness;
  }

  constructor(name, dataDir, eve, driver, port, network, ownNetwork, recheckAfter) {
    this.name = name;
    this.dataDir = dataDir;
    this.network = network;
    this.ownNetwork = ownNetwork;
    this.recheckAfter = recheckAfter;
    this.eve = eve;
    this.driver = driver;
    this.port = port;
    this.browser = null;
    this.shots = 0;
    this.clipboard = null;
    this.github = null;
    this.zkillboard = null;
  }

  /** Starts the app and waits for its first screen. */
  async open() {
    this.browser = await remote({
      hostname: "127.0.0.1",
      port: this.port,
      logLevel: "warn",
      connectionRetryTimeout: 60000,
      waitforTimeout: 10000,
      capabilities: {
        "tauri:options": {
          application: APP,
          args: [
            "--e2e-data-dir",
            this.dataDir,
            "--e2e-fake-eve",
            this.eve.url,
            "--e2e-network",
            this.network,
            ...(this.recheckAfter === null ? [] : ["--e2e-recheck-after", String(this.recheckAfter)]),
            ...(this.github === null ? [] : ["--e2e-github", this.github.url]),
            ...(this.zkillboard === null ? [] : ["--e2e-zkillboard", this.zkillboard.url]),
          ],
        },
      },
    });
    await this.browser.$(".shell main:not([aria-busy])").waitForExist({ timeout: 30000 });
    return this.browser;
  }

  /** Quits the app and starts it again on the same data directory. */
  async restart() {
    await this.browser.deleteSession();
    this.browser = null;
    return this.open();
  }

  /**
   * Quits the app cleanly, as the OS asks it to at logout (SIGTERM), so it
   * says goodbye to its peers. (Closing the window through WebDriver kills
   * it instead.) Start it again with `open()`.
   */
  async quit() {
    await this.#signal("-TERM");
  }

  /**
   * Kills the app outright, so it can't say goodbye to its peers: their
   * connection to it just drops. Start it again with `open()`.
   */
  async kill() {
    await this.#signal("-KILL");
  }

  async #signal(signal) {
    await new Promise((done) => execFile("pkill", [signal, "-f", this.#appPattern()], () => done()));
    await this.#waitForAppExit();
    await this.browser.deleteSession().catch(() => {});
    this.browser = null;
  }

  /** Matches this harness's app process on its command line. */
  #appPattern() {
    return `^${APP} .*--e2e-data-dir ${this.dataDir}( |$)`;
  }

  async #waitForAppExit() {
    if (!(await this.#appExited(10000))) throw new Error(`${this.name}'s app didn't exit`);
  }

  /** Waits up to `ms` for this harness's app to exit; false if it hasn't. */
  async #appExited(ms) {
    const running = () =>
      new Promise((done) => execFile("pgrep", ["-f", this.#appPattern()], (error) => done(!error)));
    const deadline = Date.now() + ms;
    while (await running()) {
      if (Date.now() > deadline) return false;
      await sleep(20);
    }
    return true;
  }

  /** Saves a screenshot named after the test and `step`. */
  async shot(step) {
    if (this.browser === null) return;
    mkdirSync(SHOTS, { recursive: true });
    const n = String(++this.shots).padStart(2, "0");
    await this.browser.saveScreenshot(join(SHOTS, `${this.name}-${n}-${step}.png`));
  }

  /**
   * Puts `text` on the system clipboard (the Xvfb display's), owned by a
   * helper process until the next call or `stop()`.
   */
  async setClipboard(text) {
    if (this.clipboard) await stop(this.clipboard);
    this.clipboard = start(SET_CLIPBOARD, [text]);
    const line = await firstLine(this.clipboard);
    if (line !== "ready") throw new Error(`set_clipboard printed ${line}`);
  }

  /** The system clipboard's text (the Xvfb display's, shared by all apps). */
  async clipboardText() {
    return new Promise((done, fail) =>
      execFile(GET_CLIPBOARD, [], (error, stdout) => (error ? fail(error) : done(stdout))),
    );
  }

  /** The URLs the app has asked the system's default browser to open, in order. */
  openedInBrowser() {
    if (!existsSync(this.opened)) return [];
    return readFileSync(this.opened, "utf8").split("\n").filter(Boolean);
  }

  /** Stops everything and removes the data directory. */
  async stop() {
    if (this.browser !== null) {
      await this.browser.deleteSession().catch(() => {});
    }
    // WebKitWebDriver ends the app only after it has answered deleteSession,
    // so stopping the driver at once can kill it first and orphan the app.
    // An orphan holds the test runner's stderr open, and `npm test` never
    // exits (#269).
    if (!(await this.#appExited(5000))) {
      console.warn(`${this.name}'s app was still running 5 s after its session ended; killing it`);
      await new Promise((done) => execFile("pkill", ["-KILL", "-f", this.#appPattern()], () => done()));
    }
    if (this.clipboard) await stop(this.clipboard);
    await stop(this.driver);
    await this.eve.stop();
    this.github?.stop();
    rmSync(this.dataDir, { recursive: true, force: true });
    rmSync(this.opened, { force: true });
    rmSync(this.recorder, { force: true });
    if (this.ownNetwork) rmSync(this.network, { recursive: true, force: true });
  }
}

/**
 * A test's `options` as `Harness.start` takes them: `kills: true` starts a
 * fake zKillboard, one for all the test's apps, as `harness.zkillboard`.
 */
async function withFakes({ kills = false, ...options }) {
  return kills ? { ...options, zkillboard: await FakeZkillboard.start() } : options;
}

/**
 * A test against its own fresh app: `body` gets the opened harness.
 * Everything is stopped afterwards; a failure leaves a screenshot.
 * `options` are `Harness.start`'s, or `kills: true` for a fake zKillboard.
 * `skip`, the reason as a string, quarantines the test
 * (docs/agents/testing.md).
 */
export function appTest(title, name, body, { skip = false, ...options } = {}) {
  test(title, { skip }, async () => {
    const startOptions = await withFakes(options);
    try {
      const harness = await Harness.start(name, null, startOptions);
      try {
        await harness.open();
        await body(harness, harness.browser);
      } catch (e) {
        await harness.shot("failed").catch(() => {});
        throw e;
      } finally {
        await harness.stop();
      }
    } finally {
      startOptions.zkillboard?.stop();
    }
  });
}

/**
 * A test with two fresh apps, A and B, on one test network: `body` gets both
 * opened harnesses. Everything is stopped afterwards; a failure leaves a
 * screenshot of each. `options` are as for `appTest`, for both apps, which
 * share the fake zKillboard.
 */
export function sharedTest(title, name, body, options = {}) {
  appsTest(["a", "b"], title, name, body, options);
}

/** [`sharedTest`] with three apps, A, B and C. */
export function sharedTest3(title, name, body, options = {}) {
  appsTest(["a", "b", "c"], title, name, body, options);
}

/** A test with one fresh app per letter in `apps`, on one test network. */
function appsTest(apps, title, name, body, { skip = false, ...options }) {
  test(title, { skip }, async () => {
    const network = mkdtempSync(join(tmpdir(), "polarized-e2e-net-"));
    const startOptions = await withFakes(options);
    const harnesses = [];
    try {
      for (const app of apps) {
        harnesses.push(await Harness.start(`${name}-${app}`, network, startOptions));
      }
      for (const harness of harnesses) await harness.open();
      await body(...harnesses);
    } catch (e) {
      for (const harness of harnesses) await harness.shot("failed").catch(() => {});
      throw e;
    } finally {
      for (const harness of harnesses) await harness.stop();
      startOptions.zkillboard?.stop();
      rmSync(network, { recursive: true, force: true });
    }
  });
}
