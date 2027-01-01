import { expect, test } from "vitest";
import { keptText } from "./keptChains";

const S = 1000;
const MIN = 60 * S;

test("a chain with a panel open in it hides once that is closed", () => {
  expect(keptText({ kind: "Panel" }, 0)).toBe("Nobody here, hides once you close the panel");
});

test("a chain that shows for the picked route says so, and not when it hides", () => {
  expect(keptText({ kind: "Route" }, 0)).toBe("Nobody here, shown for the route");
});

test("a chain that waits says in how many minutes it hides, rounded up", () => {
  const says = (left: number) => keptText({ kind: "Wait", hides_at: 10 * MIN }, 10 * MIN - left);
  expect(says(5 * MIN)).toBe("Nobody here, hides in 5 min");
  expect(says(5 * MIN - S)).toBe("Nobody here, hides in 5 min");
  expect(says(4 * MIN)).toBe("Nobody here, hides in 4 min");
  expect(says(MIN + S)).toBe("Nobody here, hides in 2 min");
  expect(says(MIN)).toBe("Nobody here, hides in less than 1 min");
  expect(says(S)).toBe("Nobody here, hides in less than 1 min");
  // Until Rust pushes the view without it.
  expect(says(-S)).toBe("Nobody here, hides in less than 1 min");
});
