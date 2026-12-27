import { describe, expect, test, vi } from "vitest";
import { FieldEdit } from "./fieldEdit.svelte";

/** A key press as the field reads it. Node has no KeyboardEvent. */
function key(
  name: string,
  mods: { metaKey?: boolean; ctrlKey?: boolean } = {},
) {
  return Object.assign(new Event("keydown", { cancelable: true }), {
    key: name,
    metaKey: false,
    ctrlKey: false,
    isComposing: false,
    ...mods,
  }) as unknown as KeyboardEvent;
}

describe("FieldEdit", () => {
  test("a field you aren't editing shows the latest pushed value", () => {
    const field = new FieldEdit("Staging", vi.fn());
    expect(field.draft).toBe("Staging");
    field.pushed("Farm");
    expect(field.draft).toBe("Farm");
    expect(field.editing).toBe(false);
  });

  test("Enter commits a single-line field with what you typed", async () => {
    const commit = vi.fn(() => Promise.resolve());
    const field = new FieldEdit("Staging", commit);
    field.draft = "Farm";
    expect(field.editing).toBe(true);

    await field.keydown(key("Enter"));
    expect(commit).toHaveBeenCalledExactlyOnceWith("Farm");
    expect(field.editing).toBe(false);
    expect(field.draft).toBe("Farm");
  });

  test("committing an unchanged value writes nothing", async () => {
    const commit = vi.fn(() => Promise.resolve());
    const field = new FieldEdit("Staging", commit);
    await field.commit();
    field.draft = "Farm";
    field.draft = "Staging";
    await field.keydown(key("Enter"));
    // Rust trims, so spacing alone changes nothing either.
    field.draft = " Staging ";
    await field.commit();
    expect(commit).not.toHaveBeenCalled();
    expect(field.editing).toBe(false);
  });

  test("Enter in a multi-line field adds a line, and Cmd or Ctrl+Enter commits it", async () => {
    const commit = vi.fn(() => Promise.resolve());
    const field = new FieldEdit("", commit, { multiline: true });
    field.draft = "Ask first";

    const enter = key("Enter");
    await field.keydown(enter);
    expect(enter.defaultPrevented).toBe(false);
    expect(commit).not.toHaveBeenCalled();

    await field.keydown(key("Enter", { metaKey: true }));
    expect(commit).toHaveBeenLastCalledWith("Ask first");
    field.draft = "Ask twice";
    await field.keydown(key("Enter", { ctrlKey: true }));
    expect(commit).toHaveBeenLastCalledWith("Ask twice");
  });

  test("Esc in a changed field puts the old value back and is handled there", async () => {
    const commit = vi.fn(() => Promise.resolve());
    const field = new FieldEdit("Staging", commit);
    field.draft = "Farm";

    const esc = key("Escape");
    await field.keydown(esc);
    expect(esc.defaultPrevented).toBe(true);
    expect(field.draft).toBe("Staging");
    expect(field.editing).toBe(false);
    expect(commit).not.toHaveBeenCalled();
  });

  test("Esc in an unchanged field passes up", async () => {
    const field = new FieldEdit("Staging", vi.fn());
    const esc = key("Escape");
    await field.keydown(esc);
    expect(esc.defaultPrevented).toBe(false);
  });

  test("a failed commit keeps what you typed and the error, until you commit again", async () => {
    const commit = vi.fn((): Promise<unknown> =>
      Promise.reject({ kind: "InvalidArgument", message: "Too long" }),
    );
    const field = new FieldEdit("Staging", commit);
    field.draft = "Farm";

    await field.commit();
    expect(field.draft).toBe("Farm");
    expect(field.failure).toBe("Too long");
    expect(field.editing).toBe(true);

    field.pushed("Other");
    expect(field.draft).toBe("Farm");

    commit.mockImplementationOnce(() => Promise.resolve());
    await field.commit();
    expect(field.failure).toBeNull();
    expect(field.editing).toBe(false);
  });

  test("Esc after a failed commit puts the old value back and clears the error", async () => {
    const field = new FieldEdit("Staging", () =>
      Promise.reject(new Error("No")),
    );
    field.draft = "Farm";
    await field.commit();
    await field.keydown(key("Escape"));
    expect(field.draft).toBe("Staging");
    expect(field.failure).toBeNull();
  });

  test("the field is being edited while its commit runs", async () => {
    let finish!: () => void;
    const field = new FieldEdit(
      "Staging",
      () => new Promise<void>((resolve) => (finish = resolve)),
    );
    field.draft = "Farm";
    const running = field.commit();
    expect(field.editing).toBe(true);
    finish();
    await running;
    expect(field.editing).toBe(false);
  });

  test("a commit while one runs writes nothing more and waits for it", async () => {
    let finish!: () => void;
    const write = vi.fn(() => new Promise<void>((resolve) => (finish = resolve)));
    const field = new FieldEdit("Staging", write);
    field.draft = "Farm";
    const first = field.commit();
    let closed = false;
    const second = field.commit().then((done) => (closed = done));
    await Promise.resolve();
    expect(closed).toBe(false);
    finish();
    await Promise.all([first, second]);
    expect(write).toHaveBeenCalledOnce();
    expect(closed).toBe(true);
  });

  test("a commit says whether the field holds nothing uncommitted afterwards", async () => {
    const field = new FieldEdit("Staging", () => Promise.reject(new Error("refused")));
    expect(await field.commit()).toBe(true);
    field.draft = "Farm";
    expect(await field.commit()).toBe(false);
    expect(field.draft).toBe("Farm");
  });

  test("a peer's change while you edit shows as their value, and your text stays", () => {
    const field = new FieldEdit("Staging", vi.fn());
    expect(field.peerValue).toBeNull();
    field.draft = "Farm";
    field.pushed("Hold");
    expect(field.draft).toBe("Farm");
    expect(field.peerValue).toBe("Hold");

    // A peer who typed the same as you, or only spacing apart, isn't news.
    field.pushed("Farm ");
    expect(field.peerValue).toBeNull();
  });

  test("Use theirs takes the peer's value and ends the edit, writing nothing", () => {
    const commit = vi.fn(() => Promise.resolve());
    const field = new FieldEdit("Staging", commit);
    field.draft = "Farm";
    field.pushed("Hold");

    field.useTheirs();
    expect(field.draft).toBe("Hold");
    expect(field.peerValue).toBeNull();
    expect(field.editing).toBe(false);
    expect(commit).not.toHaveBeenCalled();
  });

  test("if you commit over a peer's change, your value wins", async () => {
    const commit = vi.fn(() => Promise.resolve());
    const field = new FieldEdit("Staging", commit);
    field.draft = "Farm";
    field.pushed("Hold");
    await field.commit();
    expect(commit).toHaveBeenCalledExactlyOnceWith("Farm");
    expect(field.peerValue).toBeNull();
  });

  test("Esc after a peer's change shows their value", async () => {
    const field = new FieldEdit("Staging", vi.fn());
    field.draft = "Farm";
    field.pushed("Hold");
    await field.keydown(key("Escape"));
    expect(field.draft).toBe("Hold");
  });

  describe("Esc while a commit runs", () => {
    /** A field whose "Farm" is being written, with "Typo" typed over it and Esc pressed. */
    async function putBack() {
      let finish!: () => void;
      const write = vi.fn(() => new Promise<void>((resolve) => (finish = resolve)));
      const field = new FieldEdit("Staging", write);
      field.draft = "Farm";
      const running = field.commit();
      field.draft = "Typo";
      await field.keydown(key("Escape"));
      expect(field.draft).toBe("Staging");
      const written = () => {
        finish();
        return running;
      };
      return { field, write, written };
    }

    test("shows the committed value once it is pushed, and writes nothing more", async () => {
      const { field, write, written } = await putBack();
      expect(await written()).toBe(true);
      expect(field.editing).toBe(false);
      field.pushed("Farm");
      expect(field.draft).toBe("Farm");

      // Leaving the field doesn't write the old value over the new one.
      await field.commit();
      expect(write).toHaveBeenCalledExactlyOnceWith("Farm");
    });

    test("shows the committed value when its push comes before the write returns", async () => {
      const { field, written } = await putBack();
      field.pushed("Farm");
      await written();
      expect(field.draft).toBe("Farm");
      expect(field.editing).toBe(false);
    });

    test("keeps what you type after it, and the commit isn't a peer's change", async () => {
      const { field, written } = await putBack();
      field.draft = "Hold";
      await written();
      field.pushed("Farm");
      expect(field.draft).toBe("Hold");
      expect(field.editing).toBe(true);
      expect(field.peerValue).toBeNull();
    });
  });

  test("the old value typed again while a commit runs is a change of its own", async () => {
    let finish!: () => void;
    const field = new FieldEdit(
      "Staging",
      () => new Promise<void>((resolve) => (finish = resolve)),
    );
    field.draft = "Farm";
    const running = field.commit();
    field.draft = "Staging";
    finish();
    await running;
    field.pushed("Farm");
    expect(field.draft).toBe("Staging");
    expect(field.editing).toBe(true);
  });

  test("a value chosen over typed text replaces it and commits once", async () => {
    const commit = vi.fn(() => Promise.resolve());
    const field = new FieldEdit("", commit);
    field.draft = "B27";

    await field.replace("B274");

    expect(commit).toHaveBeenCalledExactlyOnceWith("B274");
    expect(field.draft).toBe("B274");
    expect(field.editing).toBe(false);
  });

  test("a value chosen while a commit runs waits for it, then commits", async () => {
    let finish = () => {};
    const commit = vi
      .fn<(v: string) => Promise<void>>()
      .mockImplementationOnce(() => new Promise<void>((done) => (finish = done)))
      .mockResolvedValue(undefined);
    const field = new FieldEdit("", commit);
    field.draft = "B27";
    const typed = field.commit();

    const chosen = field.replace("B274");
    finish();
    await Promise.all([typed, chosen]);

    expect(commit.mock.calls).toEqual([["B27"], ["B274"]]);
    expect(field.draft).toBe("B274");
  });

  test("a value chosen as focus leaves commits once, with the chosen value", async () => {
    const commit = vi.fn(() => Promise.resolve());
    const field = new FieldEdit("", commit);
    field.draft = "N1";

    // Tab on a match: the match is taken, then leaving commits too.
    const chosen = field.replace("N110");
    const left = field.commit();
    await Promise.all([chosen, left]);

    expect(commit).toHaveBeenCalledExactlyOnceWith("N110");
  });
});
