import { describe, expect, test, vi } from "vitest";
import { holdsDraft, keepDraft } from "./signatureSection";

describe("holdsDraft", () => {
  test("an Add box with nothing typed holds no draft", () => {
    expect(holdsDraft({ sigId: "", name: "  " })).toBe(false);
  });

  test("a typed ID or name is a draft", () => {
    expect(holdsDraft({ sigId: "ABC", name: "" })).toBe(true);
    expect(holdsDraft({ sigId: "", name: "Ruined Site" })).toBe(true);
  });
});

describe("keepDraft", () => {
  test("an Add box holding a draft shows it and keeps the panel", async () => {
    const show = vi.fn();
    expect(await keepDraft(() => true, show)()).toBe(false);
    expect(show).toHaveBeenCalledOnce();
  });

  test("an Add box with no draft leaves the panel to close", () => {
    const show = vi.fn();
    expect(keepDraft(() => false, show)()).toBeUndefined();
    expect(show).not.toHaveBeenCalled();
  });
});
