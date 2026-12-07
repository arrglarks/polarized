import { describe, expect, test } from "vitest";
import { needsAttention, statusText } from "./characters";

const now = 1_800_000_000_000;

describe("statusText", () => {
  test("says a working login is logged in", () => {
    expect(statusText({ kind: "Ok" }, now)).toBe("Logged in");
  });

  test("tells the user to log in again when the token expired", () => {
    expect(statusText({ kind: "TokenExpired" }, now)).toBe(
      "Login expired: log in again",
    );
  });

  test("says when an ESI error is retried", () => {
    expect(statusText({ kind: "EsiError", retry_at: now + 90_000 }, now)).toBe(
      "EVE servers unreachable, retrying in 2 min",
    );
    expect(statusText({ kind: "EsiError", retry_at: now + 20_000 }, now)).toBe(
      "EVE servers unreachable, retrying in 20 s",
    );
    expect(statusText({ kind: "EsiError", retry_at: now - 1 }, now)).toBe(
      "EVE servers unreachable, retrying",
    );
  });

  test("says offline", () => {
    expect(statusText({ kind: "Offline" }, now)).toBe("Offline");
  });
});

describe("needsAttention", () => {
  test("flags expired logins and ESI errors only", () => {
    expect(needsAttention({ kind: "Ok" })).toBe(false);
    expect(needsAttention({ kind: "Offline" })).toBe(false);
    expect(needsAttention({ kind: "TokenExpired" })).toBe(true);
    expect(needsAttention({ kind: "EsiError", retry_at: now })).toBe(true);
  });
});
