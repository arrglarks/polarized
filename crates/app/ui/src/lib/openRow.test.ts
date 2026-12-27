import { describe, expect, test } from "vitest";
import { OpenRow, type RowFocus } from "./openRow.svelte";

const [ABC, DEF, GHI] = ["ABC-123", "DEF-456", "GHI-789"];

/** An answer the test gives when it likes. */
function answerable<T>() {
  let accept!: (value: T) => void;
  const promise = new Promise<T>((resolve) => (accept = resolve));
  return { promise, accept };
}

/** A section with these rows. Every commit lands and focus is outside the
 * list, unless a test says otherwise. */
function setUp(...start: string[]) {
  let keys = start;
  /** The row focus is in. */
  const page = { focus: null as string | null };
  const seen = { focus: [] as RowFocus[], commits: [] as string[] };
  const fields = { commit: async () => true };
  const row = new OpenRow({
    keys: () => keys,
    commit(key) {
      seen.commits.push(key);
      return fields.commit();
    },
    holdsFocus: (key) => page.focus === key,
    moveFocus: (to) => seen.focus.push(to),
  });
  row.rowsChanged();
  return {
    row,
    page,
    seen,
    fields,
    /** Rust pushes these rows. */
    push(...next: string[]) {
      keys = next;
      row.rowsChanged();
    },
  };
}

describe("opening and closing", () => {
  test("no row is open at first", () => {
    expect(setUp(ABC, DEF).row.key).toBeNull();
  });

  test("pressing a row opens it, and pressing it again closes it", async () => {
    const { row, seen } = setUp(ABC, DEF);
    await row.press(ABC);
    expect(row.key).toBe(ABC);
    await row.press(ABC);
    expect(row.key).toBeNull();
    expect(seen.focus).toEqual([]);
  });

  test("opening another row closes the one open", async () => {
    const { row } = setUp(ABC, DEF);
    await row.press(ABC);
    await row.press(DEF);
    expect(row.key).toBe(DEF);
  });

  test("Esc closes the row and focuses its button", async () => {
    const { row, seen } = setUp(ABC, DEF);
    await row.press(DEF);
    await row.close();
    expect(row.key).toBeNull();
    expect(seen.focus).toEqual([{ kind: "row", key: DEF }]);
  });

  test("a second row pressed while the first's edit commits is the one that opens", async () => {
    const { row, fields } = setUp(ABC, DEF, GHI);
    await row.press(ABC);
    const landing = answerable<boolean>();
    fields.commit = () => landing.promise;
    const presses = [row.press(DEF), row.press(GHI)];
    expect(row.key).toBe(ABC);
    landing.accept(true);
    await Promise.all(presses);
    expect(row.key).toBe(GHI);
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
    expect(row.key).toBe(ABC);
    landing.accept(true);
    await press;
    expect(row.key).toBe(DEF);
  });

  test("keeps the row open when its commit fails, however it was to close", async () => {
    const { row, seen, fields } = setUp(ABC, DEF);
    await row.press(ABC);
    fields.commit = async () => false;
    await row.press(DEF);
    expect(row.key).toBe(ABC);
    await row.press(ABC);
    expect(row.key).toBe(ABC);
    await row.close();
    expect(row.key).toBe(ABC);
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
    expect(row.key).toBe(DEF);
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
    expect(row.key).toBeNull();
  });
});

describe("a pushed change", () => {
  test("the row stays open while its wormhole is in the section", async () => {
    const { row, page, seen, push } = setUp(ABC, DEF);
    await row.press(DEF);
    page.focus = DEF;
    push(DEF, GHI);
    expect(row.key).toBe(DEF);
    expect(seen.focus).toEqual([]);
  });

  test("the row closes for good when its wormhole leaves the section", async () => {
    const { row, push } = setUp(ABC, DEF);
    await row.press(ABC);
    push(DEF);
    expect(row.key).toBeNull();
    push(ABC, DEF);
    expect(row.key).toBeNull();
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
    expect(seen.focus).toEqual([{ kind: "row", key: GHI }, { kind: "row", key: ABC }, { kind: "heading" }]);
  });

  test("focus passes over rows that go with it", async () => {
    const { row, page, seen, push } = setUp(ABC, DEF, GHI);
    await row.press(DEF);
    page.focus = DEF;
    push(ABC);
    expect(seen.focus).toEqual([{ kind: "row", key: ABC }]);
  });

  test("focus elsewhere stays there", async () => {
    const { row, seen, push } = setUp(ABC, DEF);
    await row.press(ABC);
    push(DEF);
    expect(seen.focus).toEqual([]);
  });
});
