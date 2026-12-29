// Child processes of the end-to-end tests: started, stopped, and never left
// behind when the test run ends. The app is WebKitWebDriver's child, not
// ours; it and the processes under it are found and waited for through /proc.

import { spawn } from "node:child_process";
import { readdirSync, readFileSync } from "node:fs";

/** Every process started, so none outlives the test run. */
const children = new Set();
process.on("exit", () => {
  for (const child of children) child.kill("SIGKILL");
});

export function start(command, args, options = {}) {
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

export async function stop(child) {
  if (child.startError || child.exitCode !== null || child.signalCode !== null) return;
  const exited = new Promise((done) => child.once("exit", done));
  child.kill("SIGTERM");
  const timeout = setTimeout(() => child.kill("SIGKILL"), 3000);
  await exited;
  clearTimeout(timeout);
}

/** The process `pid` as Linux has it, or null once it has ended. */
function runningProcess(pid) {
  let stat;
  try {
    stat = readFileSync(`/proc/${pid}/stat`, "utf8");
  } catch {
    return null;
  }
  // The name is in brackets, and can have spaces and brackets of its own.
  const [open, close] = [stat.indexOf("("), stat.lastIndexOf(")")];
  const fields = stat.slice(close + 2).split(" ");
  const [state, parent, threads, started] = [fields[0], Number(fields[1]), Number(fields[17]), fields[19]];
  // A zombie has ended; only its parent hasn't asked how. But not while it
  // has other threads: its first one has ended, and another can still be
  // writing to the disk, with the files open and locked (#564).
  const ended = state === "X" || (state === "Z" && threads <= 1);
  return ended ? null : { pid, name: stat.slice(open + 1, close), parent, started };
}

/**
 * The process `pid` and every one under it, for `stillRunning`. Ask while it
 * runs: once it has ended, those under it have another parent.
 */
export function processTree(pid) {
  const all = readdirSync("/proc")
    .filter((name) => /^\d+$/.test(name))
    .map((name) => runningProcess(Number(name)))
    .filter((found) => found !== null);
  const tree = all.filter((found) => found.pid === pid);
  // It grows while it is gone through.
  for (const parent of tree) tree.push(...all.filter((found) => found.parent === parent.pid));
  return tree;
}

/** Waits up to `ms` for `processes` to end, and returns those that haven't. */
export async function stillRunning(processes, ms) {
  const deadline = Date.now() + ms;
  for (;;) {
    // By when it started too, as a later process can get the same ID.
    const running = processes.filter(({ pid, started }) => runningProcess(pid)?.started === started);
    if (running.length === 0 || Date.now() > deadline) return running;
    await sleep(20);
  }
}

export const sleep = (ms) => new Promise((done) => setTimeout(done, ms));
