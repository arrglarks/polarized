import { expect, test } from "vitest";
import { stillOpen } from "./openPanel";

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
