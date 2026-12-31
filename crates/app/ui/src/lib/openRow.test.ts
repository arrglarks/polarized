import { describe, expect, test } from "vitest";
import { OpenRow, type RowFocus } from "./openRow.svelte";
import type { ListedWormhole } from "./systemWormholes";

const AMARR = 30002187;
const DODIXIE = 30002659;
const [ABC, DEF, GHI] = ["ABC-123", "DEF-456", "GHI-789"];

/** An unknown system's row, or with a connection the row of that. */
function rowOf(sigId: string | null, connection?: string, far = AMARR) {
  const onMap = connection
    ? { kind: "connection", line: { id: connection }, far: { system: far } }
    : { kind: "unknown" };
  return { key: sigId ?? connection, sigId, onMap } as ListedWormhole;
}
/** A connection's row, with the signature claimed for it here, if any. */
const jumped = (connection: string, sigId: string | null = null) => rowOf(sigId, connection);

/** "c1 ABC-123", or the one there is. */
function name({ sigId, onMap }: ListedWormhole): string {
  return [onMap.kind === "connection" && onMap.line.id, sigId].filter(Boolean).join(" ");
}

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

/** A section with these rows; a sig ID alone is an unknown system's. Every
 * commit lands and focus is outside the list, unless a test says otherwise. */
function setUp(...start: (string | ListedWormhole)[]) {
  const asRows = (rows: (string | ListedWormhole)[]) => rows.map((r) => (typeof r === "string" ? rowOf(r) : r));
  let latest = asRows(start);
  /** The row focus is in. */
  const page = { focus: null as string | null };
  const seen = { focus: [] as RowFocus[], commits: [] as string[] };
  const fields = { commit: async () => true };
  const row = new OpenRow({
    rows: () => latest,
    commit(slot) {
      seen.commits.push(slot);
      return fields.commit();
    },
    holdsFocus: (slot) => page.focus === slot,
    moveFocus: (to) => seen.focus.push(to),
  });
  row.rowsChanged();
  return {
    row,
    page,
    seen,
    fields,
    /** Rust pushes these rows. */
    push(...next: (string | ListedWormhole)[]) {
      latest = asRows(next);
      row.rowsChanged();
    },
    /** The rows as listed: each one's connection and sig ID. */
    listed: () => row.rows.map(name),
    /** The row that is open, the same way. */
    open: () => row.rows.filter((r) => row.slotOf(r.key) === row.slot).map(name)[0] ?? null,
  };
}

describe("opening and closing", () => {
  test("no row is open at first", () => {
    expect(setUp(ABC, DEF).row.slot).toBeNull();
  });

  test("pressing a row opens it, and pressing it again closes it", async () => {
    const { row, seen } = setUp(ABC, DEF);
    await row.press(ABC);
    expect(row.slot).toBe(ABC);
    await row.press(ABC);
    expect(row.slot).toBeNull();
    expect(seen.focus).toEqual([]);
  });

  test("opening another row closes the one open", async () => {
    const { row } = setUp(ABC, DEF);
    await row.press(ABC);
    await row.press(DEF);
    expect(row.slot).toBe(DEF);
  });

  test("a click on the map opens a row in place of another, and never closes it (#731)", async () => {
    const { row, seen } = setUp(ABC, DEF);
    expect(await row.open(ABC)).toBe(true);
    expect(await row.open(DEF)).toBe(true);
    expect(row.slot).toBe(DEF);
    seen.commits = [];
    expect(await row.open(DEF)).toBe(true);
    expect(row.slot).toBe(DEF);
    expect(seen.commits).toEqual([]);
    expect(await row.open(GHI)).toBe(false);
    expect(row.slot).toBe(DEF);
  });

  test("a click on the map leaves the open row when its commit fails", async () => {
    const { row, fields } = setUp(ABC, DEF);
    await row.press(ABC);
    fields.commit = async () => false;
    expect(await row.open(DEF)).toBe(false);
    expect(row.slot).toBe(ABC);
  });

  test("Esc closes the row and focuses its button", async () => {
    const { row, seen } = setUp(ABC, DEF);
    await row.press(DEF);
    await row.close();
    expect(row.slot).toBeNull();
    expect(seen.focus).toEqual([{ kind: "row", slot: DEF }]);
  });

  test("a second row pressed while the first's edit commits is the one that opens", async () => {
    const { row, fields } = setUp(ABC, DEF, GHI);
    await row.press(ABC);
    const landing = answerable<boolean>();
    fields.commit = () => landing.promise;
    const presses = [row.press(DEF), row.press(GHI)];
    expect(row.slot).toBe(ABC);
    landing.accept(true);
    await Promise.all(presses);
    expect(row.slot).toBe(GHI);
  });
});

describe("a field being edited in the open row", () => {
  test("commits before another row opens", async () => {
    const { row, seen, fields } = setUp(ABC, DEF);
    await row.press(ABC);
    expect(seen.commits).toEqual([]);
    const landing = answerable<boolean>();
    fields.commit = () => landing.promise;
    const press = row.press(DEF);
    expect(seen.commits).toEqual([ABC]);
    expect(row.slot).toBe(ABC);
    landing.accept(true);
    await press;
    expect(row.slot).toBe(DEF);
  });

  test("keeps the row open when its commit fails, however it was to close", async () => {
    const { row, seen, fields } = setUp(ABC, DEF);
    await row.press(ABC);
    fields.commit = async () => false;
    await row.press(DEF);
    expect(row.slot).toBe(ABC);
    await row.press(ABC);
    expect(row.slot).toBe(ABC);
    await row.close();
    expect(row.slot).toBe(ABC);
    expect(seen.focus).toEqual([]);
  });

  test("holds nothing once its wormhole is gone, though its commit then fails", async () => {
    const { row, fields, push } = setUp(ABC, DEF);
    await row.press(ABC);
    const landing = answerable<boolean>();
    fields.commit = () => landing.promise;
    const press = row.press(DEF);
    push(DEF);
    landing.accept(false);
    await press;
    expect(row.slot).toBe(DEF);
  });

  test("a row that goes while the open one's edit commits doesn't open", async () => {
    const { row, fields, push } = setUp(ABC, DEF);
    await row.press(ABC);
    const landing = answerable<boolean>();
    fields.commit = () => landing.promise;
    const press = row.press(DEF);
    push(ABC);
    landing.accept(true);
    await press;
    expect(row.slot).toBeNull();
  });
});

describe("a pushed change", () => {
  test("the row stays open while its wormhole is in the section", async () => {
    const { row, page, seen, push } = setUp(ABC, DEF);
    await row.press(DEF);
    page.focus = DEF;
    push(DEF, GHI);
    expect(row.slot).toBe(DEF);
    expect(seen.focus).toEqual([]);
  });

  test("the row closes for good when its wormhole leaves the section", async () => {
    const { row, push } = setUp(ABC, DEF);
    await row.press(ABC);
    push(DEF);
    expect(row.slot).toBeNull();
    push(ABC, DEF);
    expect(row.slot).toBeNull();
  });

  test("a field being edited in it commits as it goes", async () => {
    const { row, seen, push } = setUp(ABC, DEF);
    await row.press(ABC);
    push(ABC);
    expect(seen.commits).toEqual([]);
    push(DEF);
    expect(seen.commits).toEqual([ABC]);
  });

  test("focus in it then goes to the next row, the previous one, or the heading", async () => {
    const { row, page, seen, push } = setUp(ABC, DEF, GHI);
    await row.press(DEF);
    page.focus = DEF;
    push(ABC, GHI);
    await row.press(GHI);
    page.focus = GHI;
    push(ABC);
    await row.press(ABC);
    page.focus = ABC;
    push();
    expect(seen.focus).toEqual([{ kind: "row", slot: GHI }, { kind: "row", slot: ABC }, { kind: "heading" }]);
  });

  test("focus passes over rows that go with it", async () => {
    const { row, page, seen, push } = setUp(ABC, DEF, GHI);
    await row.press(DEF);
    page.focus = DEF;
    push(ABC);
    expect(seen.focus).toEqual([{ kind: "row", slot: ABC }]);
  });

  test("focus elsewhere stays there", async () => {
    const { row, seen, push } = setUp(ABC, DEF);
    await row.press(ABC);
    push(DEF);
    expect(seen.focus).toEqual([]);
  });
});

// What identifies a row's wormhole can change while it is the same one (W16).
// The open row stays in its slot, so its fields and focus stay too.
describe("the open row follows its wormhole", () => {
  test("a signature claimed for its connection, and taken away again", async () => {
    const { row, page, seen, open, push } = setUp(jumped("c1"), ABC, DEF);
    await row.press("c1");
    page.focus = "c1";
    push(jumped("c1", ABC), DEF);
    expect(open()).toBe("c1 ABC-123");
    push(jumped("c1", DEF), ABC);
    expect(open()).toBe("c1 DEF-456");
    push(jumped("c1"), ABC, DEF);
    expect(open()).toBe("c1");
    expect(row.slot).toBe("c1");
    expect(seen.focus).toEqual([]);
  });

  test("where it leads: named, changed and set back to unknown", async () => {
    const { row, open, push } = setUp(ABC, DEF);
    await row.press(ABC);
    push(jumped("c1", ABC), DEF);
    expect(open()).toBe("c1 ABC-123");
    push(jumped("c2", ABC), DEF);
    expect(open()).toBe("c2 ABC-123");
    push(ABC, DEF);
    expect(open()).toBe("ABC-123");
    expect(row.slot).toBe(ABC);
  });

  test("told where a claimed signature leads, it stays with that and not the connection", async () => {
    const { row, open, push } = setUp(jumped("c1", ABC), DEF);
    await row.press(ABC);
    row.followSignature();
    push(jumped("c1"), jumped("c2", ABC), DEF);
    expect(open()).toBe("c2 ABC-123");
    push(jumped("c1"), ABC, DEF);
    expect(open()).toBe("ABC-123");
  });

  test("taking the signature away afterwards stays with the connection", async () => {
    const { row, open, push } = setUp(jumped("c1", ABC));
    await row.press(ABC);
    row.followSignature();
    await row.claim(async () => null);
    push(jumped("c1"), ABC);
    expect(open()).toBe("c1");
  });

  test("a claim that starts to conflict, and is settled", async () => {
    const { row, open, push } = setUp(jumped("c1", ABC));
    await row.press(ABC);
    push({ ...rowOf(ABC), onMap: { kind: "conflict", claimants: [] } });
    expect(open()).toBe("ABC-123");
    push(jumped("c1"), jumped("c2", ABC));
    expect(open()).toBe("c2 ABC-123");
  });

  test("a field about the old signature commits first", async () => {
    const { row, seen, push } = setUp(jumped("c1", ABC), DEF);
    await row.press(ABC);
    push(jumped("c1", ABC), DEF, GHI);
    expect(seen.commits).toEqual([]);
    push(jumped("c1", DEF), ABC, GHI);
    expect(seen.commits).toEqual([ABC]);
  });

  test("a field its new state doesn't have commits first", async () => {
    const conflict: ListedWormhole = { ...rowOf(ABC), onMap: { kind: "conflict", claimants: [] } };
    const removed: ListedWormhole = { ...rowOf(ABC), onMap: { kind: "removed" } };
    // Its hole type, and a connection's far side.
    const losing: [ListedWormhole, ListedWormhole][] = [
      [rowOf(ABC), conflict],
      [jumped("c1", ABC), conflict],
      [jumped("c1", ABC), removed],
      [jumped("c1", ABC), rowOf(ABC)],
      [jumped("c1", ABC), rowOf(ABC, "c2", DODIXIE)],
    ];
    for (const [from, to] of losing) {
      const { row, seen, push } = setUp(from, DEF);
      await row.press(ABC);
      push(to, DEF);
      expect(seen.commits).toEqual([ABC]);
    }
  });

  test("a field it keeps stays as it is", async () => {
    const { row, seen, push } = setUp(ABC, DEF);
    await row.press(ABC);
    push(jumped("c1", ABC), DEF);
    push(jumped("c2", ABC), DEF);
    expect(seen.commits).toEqual([]);
  });

  test("every row has a slot of its own, and another can open", async () => {
    const { row, open, push } = setUp(jumped("c1", ABC), DEF);
    await row.press(ABC);
    push(jumped("c1"), ABC, DEF);
    const slots = row.rows.map((r) => row.slotOf(r.key));
    expect(new Set(slots).size).toBe(3);
    await row.press(slots[1]);
    expect(open()).toBe("ABC-123");
    push(jumped("c1"), DEF);
    expect(row.slot).toBeNull();
  });

  test("it closes with its connection, having no signature to stay with", async () => {
    const { row, page, seen, push } = setUp(jumped("c1"), ABC);
    await row.press("c1");
    page.focus = "c1";
    push(jumped("c2", ABC));
    expect(row.slot).toBeNull();
    expect(seen.focus).toEqual([{ kind: "row", slot: ABC }]);
  });
});

describe("the open row's founding signature is switched, replacing its connection", () => {
  /** With c1's row open and its switch from ABC to DEF sent. */
  async function switching() {
    const section = setUp(jumped("c1", ABC), DEF, GHI);
    await section.row.press(ABC);
    section.page.focus = ABC;
    const answer = answerable<string | null>();
    const claimed = section.row.claim(() => answer.promise);
    return { ...section, answer, claimed };
  }
  const replaced = [ABC, jumped("c2", DEF), GHI];
  const before = ["c1 ABC-123", "DEF-456", "GHI-789"];
  const after = ["ABC-123", "c2 DEF-456", "GHI-789"];

  test("the push first: the rows stay as they were until the answer", async () => {
    const { row, seen, listed, open, push, answer, claimed } = await switching();
    push(...replaced);
    expect(listed()).toEqual(before);
    expect(open()).toBe("c1 ABC-123");
    answer.accept("c2");
    await claimed;
    expect(listed()).toEqual(after);
    expect(open()).toBe("c2 DEF-456");
    expect(row.slot).toBe(ABC);
    expect(seen.focus).toEqual([]);
  });

  test("the answer first: the old row shows until the push", async () => {
    const { row, listed, open, push, answer, claimed } = await switching();
    answer.accept("c2");
    await claimed;
    expect(listed()).toEqual(before);
    push(...replaced);
    expect(listed()).toEqual(after);
    expect(open()).toBe("c2 DEF-456");
    expect(row.slot).toBe(ABC);
  });

  test("to none, it is the connection with no signature", async () => {
    const { open, push, answer, claimed } = await switching();
    push(jumped("c3"), ABC, DEF, GHI);
    answer.accept("c3");
    await claimed;
    expect(open()).toBe("c3");
  });

  test("a claim that replaces nothing leaves the row as it is", async () => {
    const { listed, open, push, answer, claimed } = await switching();
    push(jumped("c1", DEF), ABC, GHI);
    expect(listed()).toEqual(["c1 DEF-456", "ABC-123", "GHI-789"]);
    answer.accept(null);
    await claimed;
    expect(open()).toBe("c1 DEF-456");
  });

  test("a refused switch keeps the row, and is the caller's to report", async () => {
    const { open, push, answer, claimed } = await switching();
    answer.refuse("taken");
    await expect(claimed).rejects.toBe("taken");
    push(jumped("c1", ABC), DEF, GHI);
    expect(open()).toBe("c1 ABC-123");
  });

  test("it closes if both connections are gone", async () => {
    const { row, page, seen, push, answer, claimed } = await switching();
    page.focus = ABC;
    answer.accept("c2");
    await claimed;
    push(ABC, DEF, GHI);
    expect(row.slot).toBeNull();
    expect(seen.focus).toEqual([{ kind: "row", slot: DEF }]);
  });

  test("a row closed and opened again meanwhile still follows", async () => {
    const { row, open, push, answer, claimed } = await switching();
    await row.press(ABC);
    push(...replaced);
    await row.press(ABC);
    answer.accept("c2");
    await claimed;
    expect(open()).toBe("c2 DEF-456");
  });

  test("closed, its button stays in its place", async () => {
    const { row, push, answer, claimed } = await switching();
    await row.close();
    push(...replaced);
    answer.accept("c2");
    await claimed;
    expect(row.slot).toBeNull();
    expect(row.slotOf(DEF)).toBe(ABC);
  });

  test("a row opened for something else since stays open", async () => {
    const { row, open, push, answer, claimed } = await switching();
    await row.press(GHI);
    push(...replaced);
    answer.accept("c2");
    await claimed;
    expect(open()).toBe("GHI-789");
  });

  test("the row of the signature it goes to does too, and follows the connection", async () => {
    const { row, open, push, answer, claimed } = await switching();
    await row.press(DEF);
    push(...replaced);
    answer.accept("c2");
    await claimed;
    expect(open()).toBe("c2 DEF-456");
    expect(row.slot).toBe(DEF);
  });

  test("once done, an undo that brings the old connection back is followed as any change", async () => {
    const { open, push, answer, claimed } = await switching();
    answer.accept("c2");
    await claimed;
    push(...replaced);
    push(jumped("c1", ABC), DEF, GHI);
    expect(open()).toBe("DEF-456");
  });

  // Before the first answer, the section can only name the connection the
  // first pick replaces.
  describe("and switched again before that is answered", () => {
    /** With c1's switch from ABC to DEF sent, and then GHI picked. */
    async function twice() {
      const section = await switching();
      const sent: string[] = [];
      const later = answerable<string | null>();
      const again = section.row.claim((connection) => {
        sent.push(connection);
        return later.promise;
      });
      return { ...section, sent, later, again };
    }

    test("the second is sent for the connection that the first one founded", async () => {
      const { row, sent, listed, open, push, answer, claimed, later, again } = await twice();
      await settled();
      expect(sent).toEqual([]);
      answer.accept("c2");
      await claimed;
      await settled();
      expect(sent).toEqual(["c2"]);
      push(ABC, DEF, jumped("c3", GHI));
      expect(listed()).toEqual(before);
      expect(open()).toBe("c1 ABC-123");
      later.accept("c3");
      await again;
      expect(listed()).toEqual(["ABC-123", "DEF-456", "c3 GHI-789"]);
      expect(open()).toBe("c3 GHI-789");
      expect(row.slot).toBe(ABC);
    });

    test("the row shows each in turn, whichever of push and answer comes first", async () => {
      const { row, listed, open, push, answer, claimed, later, again } = await twice();
      push(...replaced);
      expect(open()).toBe("c1 ABC-123");
      answer.accept("c2");
      await claimed;
      expect(listed()).toEqual(after);
      expect(open()).toBe("c2 DEF-456");
      push(ABC, DEF, jumped("c3", GHI));
      expect(listed()).toEqual(after);
      later.accept("c3");
      await again;
      expect(open()).toBe("c3 GHI-789");
      expect(row.slot).toBe(ABC);
    });

    test("a push of the first that comes after both answers is followed too", async () => {
      const { open, push, answer, claimed, later, again } = await twice();
      answer.accept("c2");
      await claimed;
      later.accept("c3");
      await again;
      push(...replaced);
      expect(open()).toBe("c2 DEF-456");
      push(ABC, DEF, jumped("c3", GHI));
      expect(open()).toBe("c3 GHI-789");
    });

    test("the second refused, the row stays with what the first one founded", async () => {
      const { open, push, answer, claimed, later, again } = await twice();
      push(...replaced);
      answer.accept("c2");
      await claimed;
      later.refuse("taken");
      await expect(again).rejects.toBe("taken");
      push(...replaced);
      expect(open()).toBe("c2 DEF-456");
    });

    test.each([
      ["refused", (first: ReturnType<typeof answerable<string | null>>) => first.refuse("taken")],
      ["replacing nothing", (first: ReturnType<typeof answerable<string | null>>) => first.accept(null)],
    ])("the first %s, the second is for the same connection", async (_how, settle) => {
      const { sent, open, push, answer, claimed, later, again } = await twice();
      settle(answer);
      await claimed.catch(() => {});
      await settled();
      expect(sent).toEqual(["c1"]);
      push(ABC, DEF, jumped("c2", GHI));
      expect(open()).toBe("c1 ABC-123");
      later.accept("c2");
      await again;
      expect(open()).toBe("c2 GHI-789");
    });

    test("back to the first signature, the old connection takes its place again", async () => {
      const { open, push, answer, claimed, later, again } = await twice();
      push(...replaced);
      answer.accept("c2");
      await claimed;
      push(jumped("c1", ABC), DEF, GHI);
      later.accept("c1");
      await again;
      expect(open()).toBe("c1 ABC-123");
    });
  });

  test("a pick after the answer but before the push is for the new connection too", async () => {
    const { row, open, push, answer, claimed } = await switching();
    answer.accept("c2");
    await claimed;
    let sent: string | null = null;
    await row.claim(async (connection) => {
      sent = connection;
      return "c3";
    });
    expect(sent).toBe("c2");
    push(ABC, DEF, jumped("c3", GHI));
    expect(open()).toBe("c3 GHI-789");
  });
});
