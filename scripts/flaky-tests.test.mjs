import assert from "node:assert/strict";
import { test } from "node:test";
import { failedTests, rank, tracked } from "./flaky-tests.mjs";

test("names the failed Rust tests in a log", () => {
  const log = [
    "2026-12-23T12:50:01.1234567Z test a_burst_of_edits ... \x1b[31mFAILED\x1b[0m",
    "2026-12-23T12:50:01.1234567Z test another ... \x1b[32mok\x1b[0m",
    "2026-12-23T12:50:01.1234567Z test gate::a_switch_off ... FAILED\r",
  ].join("\n");
  assert.deepEqual(failedTests(log), ["a_burst_of_edits", "gate::a_switch_off"]);
});

test("names each failed end-to-end test once", () => {
  const log = [
    "2026-12-23T12:50:01.1Z ✔ a map is created (120.5ms)",
    "2026-12-23T12:50:01.1Z ✖ cards stay put (as a panel comes) (4120.5ms)",
    "2026-12-23T12:50:01.1Z ✖ failing tests:",
    "2026-12-23T12:50:01.1Z ✖ cards stay put (as a panel comes) (4120.5ms)",
  ].join("\n");
  assert.deepEqual(failedTests(log), ["cards stay put (as a panel comes)"]);
});

test("names what had failed before a run was cut off", () => {
  assert.deepEqual(failedTests("2026-12-23T12:50:01.1Z ✖ cards stay put (4120.5ms)"), ["cards stay put"]);
});

const failure = (test, branch, sha, at = "2026-12-20T10:00:00Z") => ({ test, job: "ubuntu-latest", sha, branch, at, url: sha });

test("a failure is flaky if the job passed on the same commit", () => {
  const ranked = rank([failure("t", "feat/a", "1")], new Set(["1 ubuntu-latest"]));
  assert.deepEqual(ranked.map((t) => t.verdict), ["flaky"]);
});

test("a failure on main or on two branches is suspect, on one branch it is left out", () => {
  const ranked = rank(
    [
      failure("on main", "main", "1"),
      failure("on two", "feat/a", "2", "2026-12-21T10:00:00Z"),
      failure("on two", "feat/b", "3", "2026-12-19T10:00:00Z"),
      failure("on one", "feat/a", "2"),
      failure("on one", "feat/a", "4"),
    ],
    new Set(),
  );
  assert.deepEqual(ranked.map((t) => [t.test, t.verdict, t.failures, t.url]), [
    ["on two", "suspect", 2, "2"],
    ["on main", "suspect", 1, "1"],
  ]);
});

test("says whether an issue covers the test, and whether it failed since", () => {
  const issues = [
    { number: 1, title: "Flaky on CI: a_test", body: "", state: "CLOSED", closedAt: "2026-12-10T00:00:00Z" },
    { number: 2, title: "Kills", body: "`b_test` fails", state: "OPEN", closedAt: null },
  ];
  assert.equal(tracked("a_test", "2026-12-09T00:00:00Z", issues), "#1 closed");
  assert.equal(tracked("a_test", "2026-12-11T00:00:00Z", issues), "#1 closed, FAILED SINCE");
  assert.equal(tracked("b_test", "2026-12-11T00:00:00Z", issues), "#2 open");
  assert.equal(tracked("kills::b_test", "2026-12-11T00:00:00Z", issues), "#2 open");
  assert.equal(tracked("c_test", "2026-12-11T00:00:00Z", issues), "NO ISSUE");
});
