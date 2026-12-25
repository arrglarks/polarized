// Child processes of the end-to-end tests: started, stopped, and never left
// behind when the test run ends.

import { spawn } from "node:child_process";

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

export const sleep = (ms) => new Promise((done) => setTimeout(done, ms));
