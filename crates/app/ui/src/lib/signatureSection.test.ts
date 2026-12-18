import { describe, expect, test, vi } from "vitest";
import { commitSection, holdsDraft } from "./signatureSection";

const committing = (left: boolean) => ({ commit: vi.fn(async () => left) });

describe("holdsDraft", () => {
  test("an Add box with nothing typed holds no draft", () => {
    expect(holdsDraft({ sigId: "", name: "  " })).toBe(false);
  });

  test("a typed ID or name is a draft", () => {
    expect(holdsDraft({ sigId: "ABC", name: "" })).toBe(true);
    expect(holdsDraft({ sigId: "", name: "Ruined Site" })).toBe(true);
  });
});

describe("commitSection", () => {
  test("commits every row's name and is settled when all of them are", async () => {
    const rows = [committing(true), committing(true)];
    expect(await commitSection(rows, null)).toBe(true);
    expect(rows[0].commit).toHaveBeenCalledOnce();
    expect(rows[1].commit).toHaveBeenCalledOnce();
  });

  test("a failed name keeps the section from settling", async () => {
    expect(await commitSection([committing(true), committing(false)], null)).toBe(false);
  });

  test("an Add box holding a draft keeps it, shown, but the names still commit", async () => {
    const row = committing(true);
    const show = vi.fn();
    expect(await commitSection([row], show)).toBe(false);
    expect(row.commit).toHaveBeenCalledOnce();
    expect(show).toHaveBeenCalledOnce();
  });
});
