import { expect, test } from "vitest";
import { removeExpiredQuestion } from "./removeExpired";

test("switching it on asks nothing if nothing is due", () => {
  expect(removeExpiredQuestion({ kind: "Switched" })).toBe(null);
});

test("it says how many connections go for everyone, and how many systems hide here", () => {
  expect(removeExpiredQuestion({ kind: "NeedsConfirmation", connections: 12, systems: 8 })).toEqual({
    message: "Remove 12 expired connections for everyone?",
    detail: "8 systems will be hidden.",
  });
  expect(removeExpiredQuestion({ kind: "NeedsConfirmation", connections: 1, systems: 1 })).toEqual({
    message: "Remove 1 expired connection for everyone?",
    detail: "1 system will be hidden.",
  });
});

test("it leaves the systems out if none hide", () => {
  expect(removeExpiredQuestion({ kind: "NeedsConfirmation", connections: 2, systems: 0 })).toEqual({
    message: "Remove 2 expired connections for everyone?",
    detail: undefined,
  });
});
