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

import { execFile } from "node:child_process";
import { chmodSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { createInterface } from "node:readline";
import { fileURLToPath } from "node:url";
import { test } from "node:test";
import { remote } from "webdriverio";
import { startDriver, stopDriver } from "./driver.js";
import { FakeGitHub } from "./github.js";
import { processTree, start, stillRunning, stop } from "./processes.js";
import { WRITE_TIMEOUT } from "./waitUntil.js";
import { FakeZkillboard } from "./zkillboard.js";

const here = dirname(fileURLToPath(import.meta.url));
const repo = resolve(here, "../..");
const target = process.env.CARGO_TARGET_DIR ?? join(repo, "target");

/** The debug app, built with the `e2e` feature by `npm run build`. */
export const APP = join(target, "debug", "polarized");
const FAKE_EVE = join(target, "debug", "examples", "fake_eve");
const SET_CLIPBOARD = join(target, "debug", "examples", "set_clipboard");
const GET_CLIPBOARD = join(target, "debug", "examples", "get_clipboard");

/** Where screenshots go. */
export const SHOTS = resolve(process.env.E2E_SCREENSHOTS ?? join(here, "..", "screenshots"));

for (const binary of [APP, FAKE_EVE, SET_CLIPBOARD, GET_CLIPBOARD]) {
  if (!existsSync(binary)) {
    throw new Error(`${binary} is missing: run \`npm run build\` in e2e/ first`);
  }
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

  /**
   * The next login logs in this character, with the scopes a login got
   * before Polarized asked for `publicData`.
   */
  willLogInAsBefore(id, name) {
    const granted =
      "esi-location.read_location.v1 esi-location.read_ship_type.v1 esi-location.read_online.v1";
    return this.#post("fake/will-log-in", { id, name, granted });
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

  /** This fake revokes the character's logins. */
  revoke(id) {
    return this.#post("fake/revoke", { id });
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

  /** This fake alone answers what is asked about a character (where it is,
   * its ship, whether it is online) with 503 while `down`. */
  setCharactersDown(down) {
    return this.#post("fake/characters-down", { down });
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
   * without it the feed isn't reached. The caller stops it. `eveLogs: true`
   * gives the app a Documents folder with an EVE logs folder in it,
   * `harness.eveLogs`, which a `FakeLog` writes to; without it the app finds
   * no logs. `logNoticeAfter` (seconds) has the app tell so soon that the
   * chosen logs folder can't be read. `darkSystem: true` gives the app a
   * system set to dark; otherwise it is light.
   */
  static async start(name, network = null, { recheckAfter = null, release = null, zkillboard = null, eveLogs = false, logNoticeAfter = null, darkSystem = false } = {}) {
    const dataDir = mkdtempSync(join(tmpdir(), "polarized-e2e-"));
    const ownNetwork = network === null;
    network ??= mkdtempSync(join(tmpdir(), "polarized-e2e-net-"));
    const eve = await FakeEve.start(network);
    // The app's "default browser" ($BROWSER, which the opener crate obeys on
    // Linux): a script that writes down each URL instead of opening it.
    const opened = `${dataDir}-opened.txt`;
    const recorder = `${opened}.sh`;
    writeFileSync(recorder, `#!/bin/sh\nprintf '%s\\n' "$1" >> '${opened}'\n`);
    chmodSync(recorder, 0o755);
    let driver;
    try {
      driver = await startDriver({
        ...process.env,
        BROWSER: recorder,
        // What WebKitGTK takes the system's appearance from.
        GTK_THEME: darkSystem ? "Adwaita:dark" : "Adwaita",
        // Has WebKit paint on the page process's main thread, without the
        // painting threads it otherwise starts. WebKitGTK before 2.54.1
        // doesn't wait for those when it exits: one may still be freeing its
        // GL context while Mesa is torn down, which corrupts the heap and
        // crashes the process (#654). Can go once Ubuntu 26.04 has 2.54.1 or
        // later (https://bugs.webkit.org/show_bug.cgi?id=305909).
        WEBKIT_SKIA_GPU_PAINTING_THREADS: "0",
      });
    } catch (e) {
      // Nothing else will stop it, and it would keep the run alive.
      await eve.stop();
      throw e;
    }
    const harness = new Harness(name, dataDir, eve, driver, network, ownNetwork, recheckAfter);
    if (release !== null) harness.github = await FakeGitHub.start(release);
    harness.zkillboard = zkillboard;
    harness.logNoticeAfter = logNoticeAfter;
    if (eveLogs) {
      harness.documents = mkdtempSync(join(tmpdir(), "polarized-e2e-documents-"));
      harness.eveLogs = join(harness.documents, "EVE", "logs");
      // There from the start: the app looks again only once a minute.
      mkdirSync(join(harness.eveLogs, "Chatlogs"), { recursive: true });
    }
    harness.picked = `${dataDir}-picked.txt`;
    harness.opened = opened;
    harness.recorder = recorder;
    return harness;
  }

  constructor(name, dataDir, eve, driver, network, ownNetwork, recheckAfter) {
    this.name = name;
    this.dataDir = dataDir;
    this.network = network;
    this.ownNetwork = ownNetwork;
    this.recheckAfter = recheckAfter;
    this.eve = eve;
    this.driver = driver;
    this.browser = null;
    this.shots = 0;
    this.clipboard = null;
    this.github = null;
    this.zkillboard = null;
    this.documents = null;
    this.eveLogs = null;
    this.logNoticeAfter = null;
  }

  /** Starts the app and waits for its first screen. */
  async open() {
    this.browser = await remote({
      hostname: "127.0.0.1",
      port: this.driver.port,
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
            ...(this.documents === null ? [] : ["--e2e-eve-logs", this.documents]),
            ...(this.logNoticeAfter === null ? [] : ["--e2e-log-notice-after", String(this.logNoticeAfter)]),
            "--e2e-folder-picker",
            this.picked,
          ],
        },
      },
    });
    await this.browser.$(".shell main:not([aria-busy])").waitForExist({ timeout: 30000 });
    return this.browser;
  }

  /** Quits the app and starts it again on the same data directory. */
  async restart() {
    await this.#end(() => this.browser.deleteSession());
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
    await this.#end(() => this.#pkill(signal));
    await this.browser.deleteSession().catch(() => {});
    this.browser = null;
  }

  /** Sends `signal` to this harness's app, if it runs. */
  #pkill(signal) {
    return new Promise((done) => execFile("pkill", [signal, "-f", this.#appPattern()], () => done()));
  }

  /** Matches this harness's app process on its command line. */
  #appPattern() {
    return `^${APP} .*--e2e-data-dir ${this.dataDir}( |$)`;
  }

  /**
   * Has `end` end this harness's app, and waits until the app and the
   * processes under it have exited. `end` is given them, the app first.
   *
   * WebKit's processes outlive the app, for seconds on a busy disk. An app
   * started meanwhile neither reads nor writes the `localStorage`, which all
   * apps here share (#564). If any process is still there at the limit, this
   * kills it and fails.
   *
   * Except the page's process: WebKit's network process holds the
   * `localStorage`, so once that has ended, a page process that is still there
   * after 5 s is only killed. Those in #654 had crashed as they exited, and
   * the kernel was still writing their core dumps.
   */
  async #end(end) {
    const processes = await this.#processes();
    await end(processes);
    const [pages, others] = [processes.filter(isPage), processes.filter((one) => !isPage(one))];
    const left = await stillRunning(others, WRITE_TIMEOUT);
    const hung = await stillRunning(pages, 5000);
    for (const { pid } of [...left, ...hung]) {
      try {
        process.kill(pid, "SIGKILL");
      } catch {
        // It has exited since.
      }
    }
    const names = (some) => some.map(({ name, pid }) => `${name} (${pid})`).join(", ");
    if (hung.length > 0) console.warn(`${this.name}: hung as it exited, so killed: ${names(hung)}`);
    if (left.length === 0) return;
    throw new Error(`${this.name}: still running ${WRITE_TIMEOUT / 1000} s after its app was ended: ${names(left)}`);
  }

  /** This harness's app, if it runs, and the processes under it. */
  async #processes() {
    const pids = await new Promise((done) =>
      execFile("pgrep", ["-f", this.#appPattern()], (_, stdout) => done(stdout.split("\n").filter(Boolean))),
    );
    return pids.flatMap((pid) => processTree(Number(pid)));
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

  /**
   * From now on the user picks `folder` whenever the app asks for one, or
   * cancels if it is null, as they do until this is called. No dialog opens.
   */
  willPickFolder(folder) {
    writeFileSync(this.picked, folder ?? "");
  }

  /** The URLs the app has asked the system's default browser to open, in order. */
  openedInBrowser() {
    if (!existsSync(this.opened)) return [];
    return readFileSync(this.opened, "utf8").split("\n").filter(Boolean);
  }

  /** Stops everything and removes the data directory. */
  async stop() {
    try {
      await this.#end(async ([app]) => {
        await this.browser?.deleteSession().catch(() => {});
        // WebKitWebDriver ends the app only after it has answered
        // deleteSession, so stopping the driver at once can kill it first
        // and orphan the app. An orphan holds the test runner's stderr open,
        // and `npm test` never exits (#269).
        if (app && (await stillRunning([app], 5000)).length > 0) {
          console.warn(`${this.name}'s app was still running 5 s after its session ended; killing it`);
          await this.#pkill("-KILL");
        }
      });
    } finally {
      await this.#cleanUp();
    }
  }

  /** Stops the app's fakes and driver, and removes its files. */
  async #cleanUp() {
    if (this.clipboard) await stop(this.clipboard);
    await stopDriver(this.driver);
    await this.eve.stop();
    this.github?.stop();
    rmSync(this.dataDir, { recursive: true, force: true });
    if (this.documents !== null) rmSync(this.documents, { recursive: true, force: true });
    rmSync(this.picked, { force: true });
    rmSync(this.opened, { force: true });
    rmSync(this.recorder, { force: true });
    if (this.ownNetwork) rmSync(this.network, { recursive: true, force: true });
  }
}

/** Whether it is WebKit's page process. Linux cuts names to 15 characters. */
const isPage = ({ name }) => name === "WebKitWebProces";

/**
 * A test's `options` as `Harness.start` takes them: `kills: true` starts a
 * fake zKillboard, one for all the test's apps, as `harness.zkillboard`.
 */
async function withFakes({ kills = false, ...options }) {
  return kills ? { ...options, zkillboard: await FakeZkillboard.start() } : options;
}

/**
 * Runs `body`, then stops every one of `harnesses`, to which it can add. If it
 * fails, that leaves a screenshot of each.
 */
async function stoppingAfterwards(harnesses, body) {
  const failures = [];
  try {
    await body();
  } catch (e) {
    failures.push(e);
    for (const harness of harnesses) await harness.shot("failed").catch(() => {});
  }
  for (const harness of harnesses) await harness.stop().catch((e) => failures.push(e));
  if (failures.length === 0) return;
  // Only said, as throwing them would hide why `body` failed.
  for (const e of failures.slice(1)) console.error("not stopped cleanly either:", e);
  throw failures[0];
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
      await stoppingAfterwards([harness], async () => {
        await harness.open();
        await body(harness, harness.browser);
      });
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
      await stoppingAfterwards(harnesses, async () => {
        for (const app of apps) {
          harnesses.push(await Harness.start(`${name}-${app}`, network, startOptions));
        }
        for (const harness of harnesses) await harness.open();
        await body(...harnesses);
      });
    } finally {
      startOptions.zkillboard?.stop();
      rmSync(network, { recursive: true, force: true });
    }
  });
}
