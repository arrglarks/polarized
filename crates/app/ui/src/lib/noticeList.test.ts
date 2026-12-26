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

  test("a waiting scan's notice goes by itself, as another says what became of it", () => {
    vi.useFakeTimers();
    const list = new NoticeList();
    list.received({ kind: "PasteWaiting", character: "Arr", system_name: "Jita" });
    list.received({ kind: "PasteIgnored", reason: "Jita isn't on the map" });
    vi.advanceTimersByTime(INFO_MS);
    expect(list.shown.map((n) => n.text)).toEqual(["Scan ignored: Jita isn't on the map"]);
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

  test("a new version is announced with the one that runs, and stays", () => {
    vi.useFakeTimers();
    const list = new NoticeList();
    list.announce({ version: "0.11.0", running: "0.10.0" });
    vi.advanceTimersByTime(INFO_MS * 10);
    expect(list.shown).toMatchObject([
      { text: "Polarized 0.11.0 is out. You have 0.10.0.", info: true, newVersion: "0.11.0" },
    ]);
  });

  test("a new version pushed again keeps its notice", () => {
    const list = new NoticeList();
    list.announce({ version: "0.11.0", running: "0.10.0" });
    const before = list.shown;
    list.announce({ version: "0.11.0", running: "0.10.0" });
    expect(list.shown).toBe(before);
  });

  test("a newer version's notice replaces the last one, and none takes it away", () => {
    const list = new NoticeList();
    list.announce({ version: "0.11.0", running: "0.10.0" });
    list.show("Couldn't save");
    list.announce({ version: "0.12.0", running: "0.10.0" });
    expect(list.shown.map((n) => n.newVersion)).toEqual([undefined, "0.12.0"]);
    list.announce(null);
    expect(list.shown.map((n) => n.text)).toEqual(["Couldn't save"]);
  });
});
