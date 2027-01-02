#!/usr/bin/env node
// Splits the end-to-end test files into parts that take about as long as each
// other, going by how long each file took on CI (e2e/durations.json).
//
//   scripts/e2e-shards.mjs files [PART/PARTS]   the files of a part, or all of them
//   scripts/e2e-shards.mjs queue                all files, the longest first
//   scripts/e2e-shards.mjs update [RUN_ID...]   refresh e2e/durations.json from these CI
//                                               runs, by default the last 10 green ones on main
//
// `npm --prefix e2e test` runs `files`. `scripts/e2e-linux.sh` takes the files
// of `queue` one by one, as CPUs come free. A file that durations.json doesn't
// have yet counts as an average one, so it only needs a refresh once the
// parts drift apart. `update` needs `gh`, logged in.

import { execFile } from "node:child_process";
import { readdirSync, readFileSync, writeFileSync } from "node:fs";
import { basename } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { promisify } from "node:util";

const run = promisify(execFile);
const TESTS = new URL("../e2e/tests/", import.meta.url);
const DURATIONS = new URL("../e2e/durations.json", import.meta.url);

/** Seconds that part 1 spends on linting the e2e seam, which only it does. */
const LINT = 17;

/** What tells how long a file takes: its duration, or else the average. */
function durationOf(files, durations) {
  const known = files.map((f) => durations[f]).filter((d) => d !== undefined);
  const average = known.length > 0 ? known.reduce((a, b) => a + b) / known.length : 1;
  return (file) => durations[file] ?? average;
}

/** `files`, the longest first. By name among equals, so that the order is always the same. */
export function longestFirst(files, durations) {
  const duration = durationOf(files, durations);
  return files.toSorted((a, b) => duration(b) - duration(a) || (a < b ? -1 : 1));
}

/**
 * Deals `files` out to `parts` parts: the longest first, each to the part
 * with the least to do. `first` is what part 1 has to do besides.
 */
export function split(files, durations, parts, first = 0) {
  const duration = durationOf(files, durations);
  const loads = Array.from({ length: parts }, (_, i) => ({ files: [], seconds: i === 0 ? first : 0 }));
  for (const file of longestFirst(files, durations)) {
    const least = loads.reduce((a, b) => (b.seconds < a.seconds ? b : a));
    least.files.push(file);
    least.seconds += duration(file);
  }
  return loads.map((load) => load.files.sort());
}

/** How long each file took, in seconds, from what e2e/lib/durations.js logged. */
export function durationsIn(log) {
  const found = log.matchAll(/\bE2E_FILE (\S+\.test\.js) (\d+)ms/g);
  return Object.fromEntries(Array.from(found, ([, file, ms]) => [file, ms / 1000]));
}

/** Each file's median over several runs, in tenths of a second, by name. */
export function medians(runs) {
  const files = [...new Set(runs.flatMap(Object.keys))].sort();
  return Object.fromEntries(
    files.map((file) => {
      const all = runs.map((r) => r[file]).filter((d) => d !== undefined).sort((a, b) => a - b);
      return [file, Math.round(all[Math.floor(all.length / 2)] * 10) / 10];
    }),
  );
}

function testFiles() {
  return readdirSync(TESTS).filter((f) => f.endsWith(".test.js")).sort();
}

function savedDurations() {
  return JSON.parse(readFileSync(DURATIONS, "utf8"));
}

function files(part) {
  let chosen = testFiles();
  if (part) {
    const [, n, parts] = /^([1-9]\d*)\/([1-9]\d*)$/.exec(part) ?? [];
    if (n === undefined || Number(n) > Number(parts)) throw new Error(`${part} isn't a part, such as 1/4`);
    chosen = split(chosen, savedDurations(), Number(parts), LINT)[n - 1];
    // Node would look for tests by itself.
    if (chosen.length === 0) throw new Error(`no files are left for part ${part}`);
  }
  for (const file of chosen) console.log(`tests/${file}`);
}

async function gh(...args) {
  const { stdout } = await run("gh", args, { maxBuffer: 1 << 30 });
  return stdout;
}

async function update(ids) {
  if (ids.length === 0) {
    const listed = await gh(
      "run", "list", "--workflow", "CI", "--branch", "main", "--event", "push", "--status", "success",
      "--limit", "10", "--json", "databaseId", "--jq", ".[].databaseId",
    );
    ids = listed.split("\n").filter(Boolean);
  }
  const runs = await Promise.all(
    ids.map(async (id) => {
      const jobs = JSON.parse(await gh("api", `repos/{owner}/{repo}/actions/runs/${id}/jobs?per_page=100`)).jobs;
      const parts = jobs.filter((j) => /^end-to-end \d+\/\d+$/.test(j.name) && j.conclusion === "success");
      const logs = await Promise.all(
        parts.map((j) => gh("api", "--allow-escape-sequences", `repos/{owner}/{repo}/actions/jobs/${j.id}/logs`)),
      );
      return Object.assign({}, ...logs.map(durationsIn));
    }),
  );
  const measured = medians(runs);
  const durations = Object.fromEntries(testFiles().filter((f) => f in measured).map((f) => [f, measured[f]]));
  if (Object.keys(durations).length === 0) throw new Error("these runs logged no durations");
  writeFileSync(DURATIONS, `${JSON.stringify(durations, null, 2)}\n`);
  const missing = testFiles().filter((f) => !(f in durations));
  console.log(`${Object.keys(durations).length} files from ${ids.length} runs in ${fileURLToPath(DURATIONS)}`);
  if (missing.length > 0) console.log(`Not in those runs: ${missing.join(", ")}`);
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const [command, ...args] = process.argv.slice(2);
  try {
    if (command === "files" && args.length <= 1) files(args[0]);
    else if (command === "queue" && args.length === 0) console.log(longestFirst(testFiles(), savedDurations()).join("\n"));
    else if (command === "update") await update(args);
    else throw new Error("usage: e2e-shards.mjs files [PART/PARTS] | queue | update [RUN_ID...]");
  } catch (e) {
    console.error(`${basename(process.argv[1])}: ${e.message}`);
    process.exit(2);
  }
}
