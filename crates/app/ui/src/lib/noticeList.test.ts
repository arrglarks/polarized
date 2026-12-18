import { afterEach, describe, expect, test, vi } from "vitest";
import { INFO_MS, NoticeList } from "./noticeList.svelte";

describe("NoticeList", () => {
  afterEach(() => vi.useRealTimers());

  test("a problem stays until dismissed", () => {
    vi.useFakeTimers();
    const list = new NoticeList();
    list.show("Couldn't save");
    vi.advanceTimersByTime(INFO_MS * 10);
    expect(list.shown.map((n) => n.text)).toEqual(["Couldn't save"]);
    list.dismiss(list.shown[0].id);
    expect(list.shown).toEqual([]);
  });

  test("good news goes by itself", () => {
    vi.useFakeTimers();
    const list = new NoticeList();
    list.show("Invite copied", true);
    list.show("Couldn't save");
    vi.advanceTimersByTime(INFO_MS);
    expect(list.shown.map((n) => n.text)).toEqual(["Couldn't save"]);
  });

  test("an undoable action is left to the undo toast", () => {
    const list = new NoticeList();
    list.received({
      kind: "Undoable",
      map_id: "m",
      token: 1,
      action: { kind: "SetUnknown", sig_id: "ABC-123" },
    } as never);
    list.received({ kind: "BackgroundFailure", message: "Sync failed" } as never);
    expect(list.shown.map((n) => n.text)).toEqual(["Sync failed"]);
  });
});
