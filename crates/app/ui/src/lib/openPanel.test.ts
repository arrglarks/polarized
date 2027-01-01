import { describe, expect, test } from "vitest";
import type { ConnectionLine, SystemCard } from "./bindings";
import { OpenPanel, type FocusIn, type FocusTarget, type PanelView } from "./openPanel.svelte";

const JITA = 30000142;
const AMARR = 30002187;
const DODIXIE = 30002659;
/** An unknown system, through a signature in Jita. */
const ABC = { system: JITA, sig_id: "ABC-123" };

const system = (id: number) => ({ id }) as SystemCard;
const line = (id: string) => ({ id }) as ConnectionLine;

/** An answer the test gives when it likes. */
function answerable<T>() {
  let accept!: (value: T) => void;
  let refuse!: (reason: unknown) => void;
  const promise = new Promise<T>((resolve, reject) => {
    accept = resolve;
    refuse = reject;
  });
  return { promise, accept, refuse };
}

/** Lets everything that is only waiting for its turn run. */
const settled = () => new Promise((resolve) => setTimeout(resolve));

/**
 * The panels of a map with Jita, Amarr and Dodixie, and connections c1 and
 * c2. Rust takes a selection at once and pushes it with the next `push`,
 * unless a test says otherwise.
 */
function setUp(start: Partial<PanelView> = {}, left = new Map<string, string>()) {
  let view: PanelView = {
    map_id: "map",
    selected: null,
    picks: 0,
    systems: [system(JITA), system(AMARR), system(DODIXIE)],
    connections: [line("c1"), line("c2")],
    ...start,
  };
  let picks = 0;
  const seen = {
    errors: [] as unknown[],
    /** Where focus was sent, in order. */
    focus: [] as FocusTarget[],
    /** The systems Rust was told to select. */
    selects: [] as (number | null)[],
    /** The connections Rust was told to claim a signature for. */
    claims: [] as string[],
    /** The signatures whose rows were opened, each with the panel showing. */
    rows: [] as [string, unknown][],
  };
  const page = { focusIn: "elsewhere" as FocusIn };
  const rust = {
    commit: async () => true,
    select: async (_system: number | null) => ++picks,
    claim: async (_connection: string): Promise<string | null> => null,
  };
  const panel = new OpenPanel({
    view: () => view,
    commit: () => rust.commit(),
    selectSystem: (_mapId, system) => {
      seen.selects.push(system);
      return rust.select(system);
    },
    claimSignature: (_mapId, connection) => {
      seen.claims.push(connection);
      return rust.claim(connection);
    },
    openRow: (sigId) => seen.rows.push([sigId, showing()]),
    focusIn: () => page.focusIn,
    moveFocus: (to) => seen.focus.push(to),
    onError: (e) => seen.errors.push(e),
  }, left);
  /** The panel showing, in a word. */
  const showing = () => {
    const now = panel.showing;
    if (now === null) return null;
    return now.kind === "system" ? now.card.id : now.line.id;
  };
  return {
    panel,
    page,
    rust,
    seen,
    showing,
    /** Rust pushes the view with these changes. */
    push(changes: Partial<PanelView>) {
      view = { ...view, ...changes };
      panel.viewChanged();
    },
  };
}

describe("the System panel", () => {
  test("shows the system Rust has selected, and follows a jump", () => {
    const { showing, push } = setUp({ selected: JITA });
    expect(showing()).toBe(JITA);
    push({ selected: AMARR });
    expect(showing()).toBe(AMARR);
    push({ selected: null });
    expect(showing()).toBeNull();
  });

  test("a picked system shows at once, and an older view doesn't undo it (#371)", async () => {
    const { panel, showing, push, rust } = setUp({ selected: JITA });
    const answer = answerable<number>();
    rust.select = () => answer.promise;
    const picked = panel.select(AMARR);
    await settled();
    expect(showing()).toBe(AMARR);
    push({ selected: JITA, picks: 0 });
    expect(showing()).toBe(AMARR);
    answer.accept(1);
    expect(await picked).toBe(true);
    push({ selected: JITA, picks: 0 });
    expect(showing()).toBe(AMARR);
  });

  test("a second pick reaches Rust only once the first is answered (#373)", async () => {
    const { panel, showing, rust, seen } = setUp();
    const first = answerable<number>();
    rust.select = () => first.promise;
    const jita = panel.select(JITA);
    await settled();
    rust.select = async () => 2;
    const amarr = panel.select(AMARR);
    await settled();
    expect(seen.selects).toEqual([JITA]);
    expect(showing()).toBe(AMARR);
    first.accept(1);
    await Promise.all([jita, amarr]);
    expect(seen.selects).toEqual([JITA, AMARR]);
    expect(showing()).toBe(AMARR);
  });

  test("a refused pick is reported, and the panel goes back to Rust's selection", async () => {
    const { panel, showing, rust, seen } = setUp({ selected: JITA });
    rust.select = () => Promise.reject("not on the map");
    await panel.select(AMARR);
    expect(seen.errors).toEqual(["not on the map"]);
    expect(showing()).toBe(JITA);
  });

  test("a jump while a field is edited moves the selection, and the panel once the edit ends", () => {
    const { panel, showing, push } = setUp({ selected: JITA });
    panel.editing = true;
    push({ selected: AMARR });
    expect(panel.selected).toBe(AMARR);
    expect(showing()).toBe(JITA);
    panel.editing = false;
    expect(showing()).toBe(AMARR);
  });

  test("an edit doesn't hold the panel of a system that has left the view", () => {
    const { panel, showing, push } = setUp({ selected: JITA });
    panel.editing = true;
    push({ selected: AMARR, systems: [system(AMARR)] });
    expect(showing()).toBe(AMARR);
    // Nor does it come back with the system.
    push({ systems: [system(JITA), system(AMARR)] });
    expect(showing()).toBe(AMARR);
  });
});

describe("a panel over the System panel", () => {
  test("shows one connection, whichever was opened last", async () => {
    const { panel, showing } = setUp({ selected: JITA });
    await panel.openConnection("c1");
    expect(showing()).toBe("c1");
    await panel.openConnection("c2");
    expect(showing()).toBe("c2");
  });

  test("closing it brings back the System panel, selection kept", async () => {
    const { panel, showing, seen } = setUp({ selected: JITA });
    await panel.openConnection("c1");
    await panel.close();
    expect(showing()).toBe(JITA);
    expect(seen.selects).toEqual([]);
  });

  test("selecting a system, or none, closes it", async () => {
    const { panel, showing } = setUp({ selected: JITA });
    await panel.openConnection("c1");
    await panel.select(AMARR);
    expect(showing()).toBe(AMARR);
    await panel.openConnection("c1");
    await panel.select(null);
    expect(showing()).toBeNull();
  });

  test("a jump leaves it open, and shows once it closes", async () => {
    const { panel, showing, push } = setUp({ selected: JITA });
    await panel.openConnection("c1");
    push({ selected: AMARR });
    expect(showing()).toBe("c1");
    expect(panel.selected).toBe(AMARR);
    await panel.close();
    expect(showing()).toBe(AMARR);
  });

  test("another connection's panel is a new one, the same connection's isn't", async () => {
    const { panel } = setUp();
    const opening = () => panel.showing?.kind === "connection" && panel.showing.opening;
    await panel.openConnection("c1");
    const first = opening();
    await panel.openConnection("c1");
    expect(opening()).toBe(first);
    await panel.openConnection("c2");
    expect(opening()).not.toBe(first);
  });
});

describe("the panel on screen, which keeps its chain (D8 of #745)", () => {
  const jita = { kind: "System", system_id: JITA };
  const c1 = { kind: "Connection", connection_id: "c1" };

  test("is the one that shows, not one that lies under it", async () => {
    const { panel } = setUp({ selected: JITA });
    expect(panel.onScreen).toEqual(jita);
    await panel.openConnection("c1");
    expect(panel.onScreen).toEqual(c1);
    await panel.close();
    expect(panel.onScreen).toEqual(jita);
    await panel.close();
    expect(panel.onScreen).toBeNull();
  });

  test("is the one an unfinished edit holds after the selection has moved on", () => {
    const { panel, push } = setUp({ selected: JITA });
    panel.editing = true;
    push({ selected: AMARR });
    expect(panel.onScreen).toEqual(jita);
    panel.editing = false;
    expect(panel.onScreen).toEqual({ ...jita, system_id: AMARR });
  });
});

describe("a map that shows again after another one", () => {
  test("has its Connection panel open, if it was left open", async () => {
    const left = new Map<string, string>();
    const before = setUp({ selected: JITA }, left);
    await before.panel.openConnection("c1");
    before.push({});
    expect(setUp({ map_id: "other", selected: JITA }, left).showing()).toBe(JITA);

    const again = setUp({ selected: JITA }, left);
    expect(again.showing()).toBe("c1");
    await again.panel.close();
    again.push({});
    expect(setUp({ selected: JITA }, left).showing()).toBe(JITA);
  });

  test("doesn't if the connection has gone meanwhile", async () => {
    const left = new Map([["map", "c1"]]);
    const { push, showing } = setUp({ selected: JITA, connections: [] }, left);
    expect(showing()).toBe(JITA);
    push({});
    push({ connections: [line("c1")] });
    expect(showing()).toBe(JITA);
  });
});

describe("an unknown system (#731)", () => {
  test("opens its signature's row in the panel of the system it leads out of", async () => {
    const { panel, showing, seen } = setUp({ selected: AMARR });
    await panel.openUnknown(ABC);
    expect(showing()).toBe(JITA);
    // Pastes go there too.
    expect(panel.selected).toBe(JITA);
    expect(seen.selects).toEqual([JITA]);
    expect(seen.rows).toEqual([["ABC-123", JITA]]);
  });

  test("closes a Connection panel for that", async () => {
    const { panel, showing, seen } = setUp({ selected: JITA });
    await panel.openConnection("c1");
    await panel.openUnknown(ABC);
    expect(showing()).toBe(JITA);
    expect(seen.rows).toEqual([["ABC-123", JITA]]);
  });

  test("opens the row before Rust has answered the selection", async () => {
    const { panel, rust, seen } = setUp();
    const answer = answerable<number>();
    rust.select = () => answer.promise;
    const opened = panel.openUnknown(ABC);
    await settled();
    expect(seen.rows).toEqual([["ABC-123", JITA]]);
    answer.accept(1);
    await opened;
  });

  test("moves focus to that system's card, wherever it was", async () => {
    for (const focusIn of ["panel", "nowhere", "elsewhere"] as const) {
      const { panel, page, seen } = setUp({ selected: JITA });
      page.focusIn = focusIn;
      await panel.openUnknown(ABC);
      expect(seen.focus).toEqual([{ kind: "system", id: JITA }]);
    }
  });

  test("opens nothing if a field being edited fails to commit", async () => {
    const { panel, rust, seen } = setUp({ selected: AMARR });
    rust.commit = async () => false;
    await panel.openUnknown(ABC);
    expect(panel.selected).toBe(AMARR);
    expect(seen.rows).toEqual([]);
    expect(seen.focus).toEqual([]);
  });
});

describe("a field being edited (ADR 0016 rule 5)", () => {
  const changes: [string, (panel: OpenPanel) => Promise<unknown>][] = [
    ["selecting a system", (panel) => panel.select(AMARR)],
    ["opening another connection", (panel) => panel.openConnection("c2")],
    ["opening an unknown system", (panel) => panel.openUnknown(ABC)],
    ["closing the panel", (panel) => panel.close()],
    ["following the connection", (panel) => panel.follow(AMARR)],
  ];

  test.each(changes)("%s waits until it has committed", async (_name, change) => {
    const { panel, showing, rust } = setUp({ selected: JITA });
    await panel.openConnection("c1");
    const commit = answerable<boolean>();
    rust.commit = () => commit.promise;
    const changed = change(panel);
    await settled();
    expect(showing()).toBe("c1");
    commit.accept(true);
    await changed;
    expect(showing()).not.toBe("c1");
  });

  test.each(changes)("%s does nothing if its commit fails", async (_name, change) => {
    const { panel, page, showing, rust, seen } = setUp({ selected: JITA });
    await panel.openConnection("c1");
    page.focusIn = "panel";
    rust.commit = async () => false;
    await change(panel);
    expect(showing()).toBe("c1");
    expect(panel.selected).toBe(JITA);
    expect(seen.selects).toEqual([]);
    expect(seen.focus).toEqual([]);
  });

  test("a committed edit no longer holds the panel, even before its field says so", async () => {
    const { panel, showing } = setUp({ selected: JITA });
    panel.editing = true;
    await panel.select(AMARR);
    expect(showing()).toBe(AMARR);
  });

  test("closing a panel leaves one opened while it committed", async () => {
    const { panel, showing, rust } = setUp({ selected: JITA });
    await panel.openConnection("c1");
    const commit = answerable<boolean>();
    rust.commit = () => commit.promise;
    const opened = panel.openConnection("c2");
    const closed = panel.close();
    commit.accept(true);
    await Promise.all([opened, closed]);
    expect(showing()).toBe("c2");
  });

  test("a System panel whose commit fails stays too", async () => {
    const { panel, showing, rust } = setUp({ selected: JITA });
    panel.editing = true;
    rust.commit = async () => false;
    await panel.close();
    expect(showing()).toBe(JITA);
  });
});

describe("a panel whose item leaves the view (#297)", () => {
  test("a connection's stays while the connection does, then closes for good", async () => {
    const { panel, showing, push } = setUp();
    await panel.openConnection("c1");
    push({ connections: [line("c2"), line("c1")] });
    expect(showing()).toBe("c1");
    // Removed, then brought back by an undo.
    push({ connections: [line("c2")] });
    expect(showing()).toBeNull();
    push({ connections: [line("c1"), line("c2")] });
    expect(showing()).toBeNull();
  });
});

describe("a connection replaced as its founding signature is switched (#397)", () => {
  /** With c1's panel open and its switch sent; c2 isn't there yet. */
  async function switching() {
    const map = setUp({ selected: JITA, connections: [line("c1"), line("c3")] });
    await map.panel.openConnection("c1");
    const answer = answerable<string | null>();
    map.rust.claim = () => answer.promise;
    const claimed = map.panel.claimOnOpen(JITA, "DEF-456");
    const { showing } = map.panel;
    const opening = showing?.kind === "connection" ? showing.opening : null;
    return { ...map, answer, claimed, opening };
  }
  const replaced = { connections: [line("c2"), line("c3")] };

  test("the push first: the old line shows until the answer, then the new one", async () => {
    const { panel, showing, push, answer, claimed, opening } = await switching();
    push(replaced);
    expect(showing()).toBe("c1");
    answer.accept("c2");
    await claimed;
    push({});
    expect(panel.showing).toEqual({ kind: "connection", line: line("c2"), opening });
  });

  test("the answer first: the old line shows until the push, then the new one", async () => {
    const { panel, showing, push, answer, claimed, opening } = await switching();
    answer.accept("c2");
    await claimed;
    push({});
    expect(showing()).toBe("c1");
    push(replaced);
    expect(panel.showing).toEqual({ kind: "connection", line: line("c2"), opening });
  });

  test("a claim that replaces nothing leaves the panel as it is", async () => {
    const { showing, push, answer, claimed } = await switching();
    answer.accept(null);
    await claimed;
    push({});
    expect(showing()).toBe("c1");
    push(replaced);
    expect(showing()).toBe(JITA);
  });

  test("it closes if both connections are gone", async () => {
    const { showing, push, answer, claimed } = await switching();
    answer.accept("c2");
    await claimed;
    push({ connections: [line("c3")] });
    expect(showing()).toBe(JITA);
  });

  test("a refused switch keeps the panel, and is the caller's to report", async () => {
    const { showing, push, answer, claimed, seen } = await switching();
    answer.refuse("taken");
    await expect(claimed).rejects.toBe("taken");
    push({});
    expect(showing()).toBe("c1");
    expect(seen.errors).toEqual([]);
    push(replaced);
    expect(showing()).toBe(JITA);
  });

  test.each([
    ["closed", (panel: OpenPanel) => panel.close()],
    ["left for another", (panel: OpenPanel) => panel.openConnection("c3")],
  ])("a panel %s and opened again before the push still follows", async (_how, leave) => {
    const { panel, showing, push, answer, claimed } = await switching();
    await leave(panel);
    await panel.openConnection("c1");
    answer.accept("c2");
    await claimed;
    push(replaced);
    expect(showing()).toBe("c2");
  });

  test.each([
    ["followed", async () => {}],
    ["closed first", (panel: OpenPanel) => panel.close()],
  ])("once done, %s, the old connection's own panel opens if it is back", async (_how, before) => {
    const { panel, showing, push, answer, claimed } = await switching();
    await before(panel);
    answer.accept("c2");
    await claimed;
    push(replaced);
    push({ connections: [line("c1"), line("c2")] });
    await panel.openConnection("c1");
    push({});
    expect(showing()).toBe("c1");
  });

  test("it doesn't move a panel opened for something else since", async () => {
    const { panel, showing, push, answer, claimed } = await switching();
    await panel.openConnection("c3");
    answer.accept("c2");
    await claimed;
    push(replaced);
    expect(showing()).toBe("c3");
  });

  test("nor open one that was closed since", async () => {
    const { panel, showing, push, answer, claimed } = await switching();
    await panel.close();
    answer.accept("c2");
    await claimed;
    push(replaced);
    expect(showing()).toBe(JITA);
  });

  test.each([
    ["refused", (first: ReturnType<typeof answerable<string | null>>) => first.refuse("late")],
    ["answered", (first: ReturnType<typeof answerable<string | null>>) => first.accept(null)],
  ])("an earlier switch %s late leaves the later one", async (_how, settle) => {
    const { panel, showing, push, rust, answer, claimed } = await switching();
    const later = answerable<string | null>();
    rust.claim = () => later.promise;
    const again = panel.claimOnOpen(JITA, "GHI-789");
    settle(answer);
    await claimed.catch(() => {});
    push(replaced);
    expect(showing()).toBe("c1");
    later.accept("c2");
    await again;
    push({});
    expect(showing()).toBe("c2");
  });

  /** With the switch sent, and then another signature picked. */
  async function twice() {
    const map = await switching();
    const later = answerable<string | null>();
    map.rust.claim = () => later.promise;
    const again = map.panel.claimOnOpen(JITA, "GHI-789");
    return { ...map, later, again };
  }

  test("a second pick before the answer is sent for the connection the first founded", async () => {
    const { panel, showing, push, seen, answer, claimed, later, again, opening } = await twice();
    await settled();
    expect(seen.claims).toEqual(["c1"]);
    push(replaced);
    expect(showing()).toBe("c1");
    answer.accept("c2");
    await claimed;
    push({});
    expect(showing()).toBe("c2");
    await settled();
    expect(seen.claims).toEqual(["c1", "c2"]);
    push({ connections: [line("c4"), line("c3")] });
    expect(showing()).toBe("c2");
    later.accept("c4");
    await again;
    push({});
    expect(panel.showing).toEqual({ kind: "connection", line: line("c4"), opening });
  });

  test("both answered before a push, the panel follows to the last one", async () => {
    const { showing, push, answer, claimed, later, again } = await twice();
    answer.accept("c2");
    await claimed;
    later.accept("c4");
    await again;
    push({});
    expect(showing()).toBe("c1");
    push({ connections: [line("c4"), line("c3")] });
    expect(showing()).toBe("c4");
  });

  test("a second pick refused leaves the panel with what the first founded", async () => {
    const { showing, push, answer, claimed, later, again } = await twice();
    answer.accept("c2");
    await claimed;
    later.refuse("taken");
    await expect(again).rejects.toBe("taken");
    push(replaced);
    expect(showing()).toBe("c2");
  });
});

describe("focus (ADR 0016 rules 21 and 34)", () => {
  const closes: [string, (panel: OpenPanel) => Promise<unknown>, FocusTarget][] = [
    ["a System panel", async () => {}, { kind: "system", id: JITA }],
    ["a Connection panel", (panel) => panel.openConnection("c1"), { kind: "heading" }],
  ];

  test.each(closes)("closing %s moves it on, from the panel or from nowhere", async (_name, open, to) => {
    for (const focusIn of ["panel", "nowhere"] as const) {
      const { panel, page, seen } = setUp({ selected: JITA });
      await open(panel);
      expect(seen.focus).toEqual([]);
      page.focusIn = focusIn;
      await panel.close();
      expect(seen.focus).toEqual([to]);
    }
  });

  test.each(closes)("closing %s leaves it where the user put it", async (_name, open) => {
    const { panel, page, seen } = setUp({ selected: JITA });
    await open(panel);
    page.focusIn = "elsewhere";
    await panel.close();
    expect(seen.focus).toEqual([]);
  });

  test("closing a panel an edit held after a jump sends it to that system's card", async () => {
    const { panel, page, push, seen } = setUp({ selected: JITA });
    panel.editing = true;
    push({ selected: AMARR });
    page.focusIn = "panel";
    await panel.close();
    expect(seen.focus).toEqual([{ kind: "system", id: JITA }]);
  });

  test("opening a panel doesn't move it", async () => {
    const { panel, page, seen } = setUp({ selected: JITA });
    page.focusIn = "panel";
    await panel.openConnection("c1");
    await panel.select(AMARR);
    expect(seen.focus).toEqual([]);
  });

  test("\"In X\" moves it to X's heading, unless it is elsewhere", async () => {
    const { panel, page, showing, seen } = setUp({ selected: JITA });
    await panel.openConnection("c1");
    page.focusIn = "elsewhere";
    await panel.follow(AMARR);
    expect(showing()).toBe(AMARR);
    expect(seen.focus).toEqual([]);

    await panel.openConnection("c1");
    page.focusIn = "panel";
    await panel.follow(JITA);
    expect(showing()).toBe(JITA);
    expect(seen.focus).toEqual([{ kind: "heading" }]);
  });
});

describe("focus when the panel's item leaves the view (rule 21)", () => {
  /** Jita's System panel, or c1's Connection panel over it, as drawn. */
  const drawn = async (over: "c1" | null, focusIn: FocusIn) => {
    const map = setUp({ selected: JITA });
    if (over) await map.panel.openConnection(over);
    map.push({});
    map.page.focusIn = focusIn;
    return map;
  };

  test("a removed connection's panel gives way to the System panel, focus on its heading", async () => {
    const { push, showing, seen } = await drawn("c1", "panel");
    push({ connections: [line("c2")] });
    expect(showing()).toBe(JITA);
    expect(seen.focus).toEqual([{ kind: "heading" }]);
    // Once: later pushes leave focus alone.
    push({ connections: [line("c2")] });
    expect(seen.focus).toHaveLength(1);
  });

  test("a hidden system's panel goes, and focus with it to the canvas", async () => {
    const { push, showing, seen } = await drawn(null, "panel");
    push({ selected: null, systems: [system(AMARR)] });
    expect(showing()).toBeNull();
    // There is no heading left, so the canvas takes it.
    expect(seen.focus).toEqual([{ kind: "heading" }]);
  });

  test("focus that isn't in the panel stays where it is", async () => {
    for (const over of ["c1", null] as const) {
      for (const focusIn of ["elsewhere", "nowhere"] as const) {
        const { push, seen } = await drawn(over, focusIn);
        push({ selected: null, systems: [], connections: [] });
        expect(seen.focus).toEqual([]);
      }
    }
  });

  test("a panel closed by hand sends it to the card alone", async () => {
    const { panel, push, seen } = await drawn(null, "panel");
    await panel.close();
    push({ selected: null, picks: 1 });
    expect(seen.focus).toEqual([{ kind: "system", id: JITA }]);
  });

  test("a connection replaced by another keeps its panel, and focus in it", async () => {
    const { panel, push, rust, showing, seen } = await drawn("c1", "panel");
    rust.claim = async () => "c3";
    await panel.claimOnOpen(JITA, "XYZ-987");
    push({ connections: [line("c2"), line("c3")] });
    expect(showing()).toBe("c3");
    expect(seen.focus).toEqual([]);
  });
});

describe("Esc on a focused card", () => {
  test("closes the card's own panel", async () => {
    const { panel, showing } = setUp({ selected: JITA });
    expect(panel.closeOwn(JITA)).toBe(true);
    await settled();
    expect(showing()).toBeNull();
  });

  test("closes nothing if another item's panel is showing", async () => {
    const { panel, showing } = setUp({ selected: JITA });
    expect(panel.closeOwn(AMARR)).toBe(false);
    // Jita is selected, but a connection's panel is over its own.
    await panel.openConnection("c1");
    expect(panel.closeOwn(JITA)).toBe(false);
    await settled();
    expect(showing()).toBe("c1");
  });
});
