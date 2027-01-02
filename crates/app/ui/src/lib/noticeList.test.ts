import { afterEach, describe, expect, test, vi } from "vitest";
import { commands } from "./bindings";
import { INFO_MS, NoticeList, type Shown } from "./noticeList.svelte";

/** What the user sees of each notice. */
const seen = (shown: Shown[]) => shown.map((n) => ({ text: n.text, info: n.info, button: n.standing?.label }));

describe("NoticeList", () => {
  afterEach(() => {
    vi.useRealTimers();
    vi.restoreAllMocks();
  });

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
    list.received({ kind: "PasteIgnored", reason: "Jita isn't showing on the map" });
    vi.advanceTimersByTime(INFO_MS);
    expect(list.shown.map((n) => n.text)).toEqual(["Scan ignored: Jita isn't showing on the map"]);
  });

  test("what a second invite added goes by itself", () => {
    vi.useFakeTimers();
    const list = new NoticeList();
    list.received({ kind: "AddressesAdded", map_id: "m", name: "Chain", added: 1 });
    expect(list.shown.map((n) => n.text)).toEqual(["Added 1 address to Chain."]);
    vi.advanceTimersByTime(INFO_MS);
    expect(list.shown).toEqual([]);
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

  describe("a gated map that needs a character switched on", () => {
    const created = { kind: "GatedMapCreated", map_id: "a", name: "Night Ops" } as const;
    const joined = { kind: "GatedMapJoined", map_id: "b", name: "Day Ops" } as const;
    const CREATED = "Switch on a character for Night Ops in the Characters menu to start syncing.";
    const JOINED =
      "Switch on a character for Day Ops in the Characters menu: the map can't arrive until one passes.";

    test("each map's notice stays until that map has one", () => {
      vi.useFakeTimers();
      const list = new NoticeList();
      list.needCharacter(["a"]);
      list.received(created);
      list.needCharacter(["a", "b"]);
      list.received(joined);
      list.show("Couldn't save");
      vi.advanceTimersByTime(INFO_MS * 10);
      expect(list.shown.map((n) => n.text)).toEqual([CREATED, JOINED, "Couldn't save"]);
      list.needCharacter(["a"]);
      expect(list.shown.map((n) => n.text)).toEqual([CREATED, "Couldn't save"]);
      list.needCharacter([]);
      expect(list.shown.map((n) => n.text)).toEqual(["Couldn't save"]);
    });

    test("there is no notice if one was switched on before it came", () => {
      const list = new NoticeList();
      list.needCharacter(["a", "b"]);
      list.needCharacter(["a"]);
      list.received(joined);
      expect(list.shown).toEqual([]);
    });

    test("the notice shows while the characters aren't known yet", () => {
      const list = new NoticeList();
      list.received(joined);
      expect(list.shown.map((n) => n.text)).toEqual([JOINED]);
    });

    test("a push that changes nothing for it keeps the list", () => {
      const list = new NoticeList();
      list.needCharacter(["a"]);
      list.received(created);
      const before = list.shown;
      list.needCharacter(["a"]);
      expect(list.shown).toBe(before);
    });
  });

  test("a new version is announced with the one that runs, and stays", () => {
    vi.useFakeTimers();
    const list = new NoticeList();
    list.announce({ version: "0.11.0", running: "0.10.0" });
    vi.advanceTimersByTime(INFO_MS * 10);
    expect(seen(list.shown)).toEqual([
      { text: "Polarized 0.11.0 is out. You have 0.10.0.", info: true, button: "View release" },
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
    expect(list.shown.map((n) => n.text)).toEqual([
      "Couldn't save",
      "Polarized 0.12.0 is out. You have 0.10.0.",
    ]);
    list.announce(null);
    expect(list.shown.map((n) => n.text)).toEqual(["Couldn't save"]);
  });

  // N4 of #541.
  test("a folder of EVE's logs that can't be read is a problem, and stays with its button", () => {
    vi.useFakeTimers();
    const list = new NoticeList();
    list.tellOfLogs({ kind: "CantRead", path: "/games/EVE/logs" });
    vi.advanceTimersByTime(INFO_MS * 10);
    expect(seen(list.shown)).toEqual([
      {
        text: "Can't read EVE's logs in /games/EVE/logs. Jumps come from EVE's servers.",
        info: false,
        button: "Choose folder…",
      },
    ]);
  });

  test("the hint for a Mac is no problem", () => {
    const list = new NoticeList();
    list.tellOfLogs({ kind: "MacHint" });
    expect(seen(list.shown)).toEqual([
      {
        text: "Polarized can map jumps within a second by reading EVE's logs.",
        info: true,
        button: "Choose folder…",
      },
    ]);
  });

  test("only the hint's button switches reading on, as ticking the setting does", async () => {
    const tick = vi.spyOn(commands, "setLogReading").mockResolvedValue(true);
    const choose = vi.spyOn(commands, "chooseLogFolder").mockResolvedValue(true);
    const list = new NoticeList();
    list.tellOfLogs({ kind: "CantRead", path: "/games/EVE/logs" });
    await list.shown[0].standing?.act();
    expect([tick.mock.calls, choose.mock.calls]).toEqual([[], [[]]]);
    list.tellOfLogs({ kind: "MacHint" });
    await list.shown[0].standing?.act();
    expect([tick.mock.calls, choose.mock.calls]).toEqual([[[true]], [[]]]);
  });

  test("the notices about EVE's logs and a new version come and go on their own", () => {
    const list = new NoticeList();
    const version = { version: "0.11.0", running: "0.10.0" };
    list.announce(version);
    list.tellOfLogs({ kind: "MacHint" });
    const before = list.shown;
    list.announce(version);
    list.tellOfLogs({ kind: "MacHint" });
    expect(list.shown).toBe(before);
    list.tellOfLogs(null);
    expect(list.shown.map((n) => n.standing?.label)).toEqual(["View release"]);
    list.tellOfLogs({ kind: "MacHint" });
    list.announce(null);
    expect(list.shown.map((n) => n.standing?.label)).toEqual(["Choose folder…"]);
  });
});
