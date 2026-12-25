#!/usr/bin/env node
// Lists the tests that look flaky in CI's recent runs, worst first.
//
//   scripts/flaky-tests.mjs [--days N]     the last 14 days by default
//
// A failure counts as flaky if the same job passed on the same commit, and as
// suspect if the test failed on main or on more than one branch. Failures on
// a single branch are left out: that branch most likely broke the test.
// Needs `gh`, logged in.

import { execFile } from "node:child_process";
import { pathToFileURL } from "node:url";
import { promisify } from "node:util";

const run = promisify(execFile);

/** The names of the tests that failed, from a job's log. */
export function failedTests(log) {
  const text = log
    .replace(/\x1b\[[0-9;]*m/g, "")
    .replace(/\r/g, "")
    .replace(/^\S+Z /gm, "");
  const names = new Set();
  for (const [, name] of text.matchAll(/^test (.+?) \.\.\. FAILED$/gm)) names.add(name);
  // Node repeats the failures under this heading. A run that was cut off has
  // no such summary, only what it printed on the way.
  const summary = text.split(/^✖ failing tests:$/m);
  for (const [, name] of summary.at(-1).matchAll(/^✖ (.+) \([\d.]+ms\)$/gm)) names.add(name);
  return [...names];
}

/**
 * Failed jobs by test, worst first. Each failure is `{ test, job, sha,
 * branch, at, url }`; `passed` has the `sha job` pairs that also passed.
 */
export function rank(failures, passed) {
  const tests = new Map();
  for (const failure of failures) {
    if (!tests.has(failure.test)) tests.set(failure.test, []);
    tests.get(failure.test).push(failure);
  }
  const ranked = [];
  for (const [test, all] of tests) {
    all.sort((a, b) => a.at.localeCompare(b.at));
    const branches = new Set(all.map((f) => f.branch));
    const flaky = all.some((f) => passed.has(`${f.sha} ${f.job}`));
    if (!flaky && !branches.has("main") && branches.size < 2) continue;
    ranked.push({
      test,
      verdict: flaky ? "flaky" : "suspect",
      failures: all.length,
      branches: branches.size,
      first: all[0].at,
      last: all.at(-1).at,
      url: all.at(-1).url,
    });
  }
  return ranked.sort((a, b) => b.failures - a.failures || b.last.localeCompare(a.last));
}

/** What the issue tracker has on a test that last failed at `last`. */
export function tracked(test, last, issues) {
  // An issue may name a Rust test without its module.
  const name = test.replace(/^(\w+::)+/, "");
  const about = issues.filter((i) => `${i.title}\n${i.body}`.includes(name));
  const open = about.find((i) => i.state === "OPEN");
  if (open) return `#${open.number} open`;
  const closed = about.sort((a, b) => b.closedAt.localeCompare(a.closedAt))[0];
  if (!closed) return "NO ISSUE";
  return `#${closed.number} closed${last > closed.closedAt ? ", FAILED SINCE" : ""}`;
}

async function gh(...args) {
  const { stdout } = await run("gh", args, { maxBuffer: 1 << 30 });
  return stdout;
}

/** `f` of every item, at most 8 at a time. */
async function each(items, f) {
  const results = [];
  const queue = items.entries();
  const worker = async () => {
    for (const [i, item] of queue) results[i] = await f(item);
  };
  await Promise.all(Array.from({ length: 8 }, worker));
  return results;
}

async function main(args) {
  let days = 14;
  if (args.length > 0) {
    days = Number(args[1]);
    if (args[0] !== "--days" || args.length !== 2 || !(days > 0)) {
      console.error("usage: scripts/flaky-tests.mjs [--days N]");
      process.exit(2);
    }
  }
  const since = new Date(Date.now() - days * 86_400_000).toISOString().slice(0, 10);
  const lines = await gh(
    "api", "--paginate",
    `repos/{owner}/{repo}/actions/workflows/ci.yml/runs?per_page=100&created=>=${since}`,
    "--jq", ".workflow_runs[] | {id, conclusion, run_attempt, head_branch}",
  );
  const runs = lines.split("\n").filter(Boolean).map((line) => JSON.parse(line));
  // GitHub gives at most 1000 runs for a search.
  if (runs.length >= 1000) console.error("Only the newest 1000 runs are counted: try fewer --days.");

  const branchOf = new Map(runs.map((r) => [r.id, r.head_branch]));
  // A run that passed at once has nothing to tell.
  const relevant = runs.filter((r) => r.conclusion !== null && (r.conclusion !== "success" || r.run_attempt > 1));
  const jobs = (
    await each(relevant, async (r) =>
      JSON.parse(await gh("api", `repos/{owner}/{repo}/actions/runs/${r.id}/jobs?filter=all&per_page=100`)).jobs,
    )
  ).flat();
  const passed = new Set(jobs.filter((j) => j.conclusion === "success").map((j) => `${j.head_sha} ${j.name}`));

  const failures = (
    await each(jobs.filter((j) => j.conclusion === "failure"), async (job) => {
      const step = job.steps?.find((s) => s.conclusion === "failure")?.name ?? "never ran";
      // Logs are deleted after a while; the failure still counts.
      const log = await gh(
        "api", "--allow-escape-sequences", `repos/{owner}/{repo}/actions/jobs/${job.id}/logs`,
      ).catch(() => "");
      let names = failedTests(log);
      if (names.length === 0) names = [`(no test named) ${job.name}: ${step}`];
      return names.map((test) => ({
        test,
        job: job.name,
        sha: job.head_sha,
        branch: branchOf.get(job.run_id),
        at: job.completed_at,
        url: job.html_url,
      }));
    })
  ).flat();

  const issues = JSON.parse(
    await gh("issue", "list", "--state", "all", "--limit", "5000", "--json", "number,title,body,state,closedAt"),
  );
  const ranked = rank(failures, passed);
  console.log(`${ranked.length} flaky or suspect in ${runs.length} runs since ${since}\n`);
  for (const t of ranked) {
    const span = `${t.first.slice(0, 10)} to ${t.last.slice(0, 10)}`;
    console.log(`${t.failures}x ${t.verdict}, ${t.branches} branch${t.branches === 1 ? "" : "es"}, ${span}, ${tracked(t.test, t.last, issues)}`);
    console.log(`   ${t.test}\n   ${t.url}`);
  }
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  await main(process.argv.slice(2));
}
