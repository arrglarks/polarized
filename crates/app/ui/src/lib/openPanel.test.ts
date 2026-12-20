import { expect, test } from "vitest";
import { openAfterSwitch, stillOpen } from "./openPanel";

// Each push of the view: the ids of the items a panel can be open for.
function afterViews(open: string | null, views: string[][]): string | null {
  return views.reduce((id, ids) => stillOpen(id, ids), open);
}

test("a panel stays open while its item stays in the view", () => {
  expect(afterViews("c1", [["c1", "c2"], ["c2", "c1"], ["c1"]])).toBe("c1");
});

test("a panel whose item left the view stays closed when it comes back (#297)", () => {
  // Removed through the removal bar, then brought back by Undo.
  expect(afterViews("c1", [["c1", "c2"], ["c2"], ["c1", "c2"]])).toBeNull();
});

test("no open panel stays closed", () => {
  expect(afterViews(null, [["c1"], []])).toBeNull();
});

test("a switched connection's panel moves to the one that took its place (#397)", () => {
  const asked = { from: "c1", to: null };
  const answered = { from: "c1", to: "c2" };
  // The push first: the panel waits for the answer.
  expect(openAfterSwitch("c1", ["c2"], asked)).toBe("c1");
  expect(openAfterSwitch("c1", ["c2"], answered)).toBe("c2");
  // The answer first: it waits for the push.
  expect(openAfterSwitch("c1", ["c1"], answered)).toBe("c1");
});

test("a switched connection's panel closes if both connections are gone", () => {
  expect(openAfterSwitch("c1", ["c3"], { from: "c1", to: "c2" })).toBeNull();
});

test("a switch doesn't move a panel opened for something else since", () => {
  expect(openAfterSwitch("c3", ["c2", "c3"], { from: "c1", to: "c2" })).toBe("c3");
  expect(openAfterSwitch(null, ["c2"], { from: "c1", to: "c2" })).toBeNull();
});
