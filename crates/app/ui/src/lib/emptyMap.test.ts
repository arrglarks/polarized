import { expect, test } from "vitest";
import { emptyMapHint } from "./emptyMap";

test("a map with hidden chains says how to show them (D49 of #745)", () => {
  expect(emptyMapHint({ has_hidden_chains: true, may_edit_homes: true })).toBe(
    "This map has hidden chains. Add a home, or pin a system in one of them, to show them.",
  );
  expect(emptyMapHint({ has_hidden_chains: true, may_edit_homes: false })).toBe(
    "This map has hidden chains. Pin a system in one of them to show it.",
  );
});

test("a map without hidden chains says how it starts", () => {
  expect(emptyMapHint({ has_hidden_chains: false, may_edit_homes: true })).toBe(
    "Add a home to start the map, then select a system to connect it to others.",
  );
  expect(emptyMapHint({ has_hidden_chains: false, may_edit_homes: false })).toBe(
    "This map has no home yet. Its owner or a manager has to add one.",
  );
});
