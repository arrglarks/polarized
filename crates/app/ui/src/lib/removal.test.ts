import { describe, expect, test, vi } from "vitest";
import type { PresenceEntry, RemovalPreview } from "./bindings";
import {
  removalHeadline,
  removalNotes,
  removalQuestion,
  RemovalWatch,
  sameTrigger,
} from "./removal";

const A = 1;
const B = 2;
const C = 3;
const P = 4;
const names: Record<number, string> = {
  [A]: "J123555",
  [B]: "J150401",
  [C]: "J105443",
  [P]: "J222914",
};
const nameOf = (id: number) => names[id] ?? String(id);

function preview(extra: Partial<RemovalPreview> = {}): RemovalPreview {
  return {
    connection: `${A}:${B}`,
    from: A,
    to: B,
    sig_id: "ABC-123",
    systems: [],
    connections: [`${A}:${B}`],
    lone_pins: [],
    paste: null,
    repoint: null,
    trigger: { kind: "Signature", system: A, sig_id: "ABC-123" },
    ...extra,
  };
}

function character(name: string, system_id: number | null): PresenceEntry {
  return {
    character_id: name.length,
    name,
    ours: false,
    online: true,
    system_id,
    system_name: null,
    ship_type_name: null,
    ship_name: null,
    last_heard_at: 0,
    stale: false,
  } as PresenceEntry;
}

/** Correcting where ABC-123 leads can still take systems. */
const taken = { systems: [B, C], connections: [`${A}:${B}`, `${B}:${C}`] };

describe("removalHeadline", () => {
  test("says that only the connection goes, naming the signature and where it leads", () => {
    expect(removalHeadline(preview(), nameOf)).toBe(
      "Removing ABC-123 (to J150401) takes only the connection to J150401",
    );
  });

  test("a connection with no signature is named by its ends", () => {
    expect(removalHeadline(preview({ sig_id: null }), nameOf)).toBe(
      "Removing J123555 ↔ J150401 takes only the connection to J150401",
    );
  });

  test("a merged hole is one connection", () => {
    const merged = preview({ connections: [`${A}:${B}`, `${A}:${B}@${A}/ABC-123`] });
    expect(removalHeadline(merged, nameOf)).toBe(
      "Removing ABC-123 (to J150401) takes only the connection to J150401",
    );
  });

  test("a conflicted signature takes every connection that claims it", () => {
    const conflicted = preview({ connections: [`${A}:${B}`, `${A}:${C}`] });
    expect(removalHeadline(conflicted, nameOf)).toBe(
      "Removing ABC-123 (to J150401) takes only 2 connections",
    );
  });
});

describe("correcting a founding signature", () => {
  test("re-pointing names where it will lead and counts what goes", () => {
    const repoint = { to: P, to_name: "J222914" };
    expect(removalHeadline(preview({ ...taken, repoint }), nameOf)).toBe(
      "Pointing ABC-123 at J222914 instead of J150401 hides 2 systems and 2 connections",
    );
    const one = { systems: [B], connections: [`${A}:${B}`] };
    expect(removalHeadline(preview({ ...one, repoint }), nameOf)).toBe(
      "Pointing ABC-123 at J222914 instead of J150401 hides 1 system and 1 connection",
    );
    expect(removalHeadline(preview({ repoint }), nameOf)).toBe(
      "Pointing ABC-123 at J222914 instead of J150401 takes only the connection to J150401",
    );
  });

  test("names a new system that isn't on the map yet", () => {
    const Q = 5;
    expect(
      removalHeadline(preview({ ...taken, repoint: { to: Q, to_name: "Amarr" } }), nameOf),
    ).toBe("Pointing ABC-123 at Amarr instead of J150401 hides 2 systems and 2 connections");
  });

  test("choosing Unknown sets it back to unknown", () => {
    expect(
      removalHeadline(preview({ ...taken, repoint: { to: null, to_name: null } }), nameOf),
    ).toBe("Setting ABC-123 (to J150401) back to unknown hides 2 systems and 2 connections");
  });
});

describe("a paste's Remove", () => {
  test("counts the missing signatures going and what they take together", () => {
    const paste = { going: ["AAA-111", "BBB-222", "CCC-333"] };
    expect(removalHeadline(preview({ sig_id: null, paste }), nameOf)).toBe(
      "Removing 3 missing signatures in J123555 takes only the connection to J150401",
    );
    const two = { connections: [`${A}:${B}`, `${A}:${C}`] };
    expect(removalHeadline(preview({ ...two, sig_id: null, paste }), nameOf)).toBe(
      "Removing 3 missing signatures in J123555 takes only 2 connections",
    );
  });

  test("one claimed signature reads as its ×", () => {
    expect(removalHeadline(preview({ paste: { going: ["ABC-123"] } }), nameOf)).toBe(
      "Removing ABC-123 (to J150401) takes only the connection to J150401",
    );
  });
});

describe("removalNotes", () => {
  test("lists pins left alone and characters inside what goes", () => {
    const notes = removalNotes(preview({ ...taken, lone_pins: [P] }), nameOf, [
      character("Ana", C),
      character("Bob", A),
      character("Cy", null),
    ]);
    expect(notes).toEqual(["J222914 stays alone, pinned", "Ana is inside J105443"]);
  });
});

describe("removalQuestion", () => {
  const ask = (p: RemovalPreview, characters: PresenceEntry[] = []) =>
    removalQuestion(p, nameOf, characters);

  test("asks with the verb what goes, and the preview is the second line", () => {
    const q = ask(preview());
    expect(q.message).toBe("Remove ABC-123?");
    expect(q.detail).toBe("Removing ABC-123 (to J150401) takes only the connection to J150401.");
    expect(q.verb).toBe("Remove");
    expect(ask(preview({ sig_id: null })).message).toBe("Remove the connection to J150401?");
    const paste = { going: ["ABC-123", "DEF-456"] };
    expect(ask(preview({ sig_id: null, paste })).message).toBe("Remove 2 missing signatures?");
  });

  test("pins left alone follow what goes", () => {
    const repoint = { to: C, to_name: "J105443" };
    expect(ask(preview({ ...taken, lone_pins: [P], repoint })).detail).toBe(
      "Pointing ABC-123 at J105443 instead of J150401 hides 2 systems and 2 connections. J222914 stays alone, pinned.",
    );
  });

  test("a repoint asks to point the signature, and Unknown to set it back", () => {
    const to = ask(preview({ repoint: { to: C, to_name: "J105443" } }));
    expect(to.message).toBe("Point ABC-123 at J105443?");
    expect(to.verb).toBe("Point at J105443");
    const unknown = ask(preview({ repoint: { to: null, to_name: null } }));
    expect(unknown.message).toBe("Set ABC-123 back to unknown?");
    expect(unknown.verb).toBe("Set back to unknown");
  });
});

describe("sameTrigger", () => {
  test("matches the same control only", () => {
    const x = { kind: "Signature", system: A, sig_id: "ABC-123" } as const;
    expect(sameTrigger(x, { ...x })).toBe(true);
    expect(sameTrigger(x, { ...x, sig_id: "DEF-456" })).toBe(false);
    expect(sameTrigger(x, { kind: "LeadsTo", system: A, sig_id: "ABC-123" })).toBe(false);
    expect(sameTrigger({ kind: "Paste", system: A }, { kind: "Paste", system: A })).toBe(true);
    expect(sameTrigger(x, null)).toBe(false);
  });
});

describe("RemovalWatch", () => {
  const closed = { asking: false, busy: false };
  const asking = { asking: true, busy: false };
  const confirming = { asking: true, busy: true };

  test("the question opens when the preview becomes this control's", () => {
    const watch = new RemovalWatch();
    expect(watch.seen(false, closed)).toBeNull();
    expect(watch.seen(true, closed)).toBe("ask");
    expect(watch.seen(true, asking)).toBeNull();
  });

  test("a preview already this control's when it appears opens it too", () => {
    expect(new RemovalWatch().seen(true, closed)).toBe("ask");
  });

  test("once cancelled it doesn't open again while the old preview lingers", () => {
    const watch = new RemovalWatch();
    watch.seen(true, closed);
    expect(watch.seen(true, closed)).toBeNull();
    expect(watch.seen(false, closed)).toBeNull();
    expect(watch.seen(true, closed)).toBe("ask");
  });

  test("a preview that stops being this control's closes the question as a Cancel", () => {
    const watch = new RemovalWatch();
    watch.seen(true, closed);
    expect(watch.seen(false, asking)).toBe("cancel");
  });

  test("while confirming, the preview going is the answer, not a Cancel", async () => {
    const watch = new RemovalWatch();
    watch.seen(true, closed);
    const gone = watch.gone();
    let done = false;
    void gone.then(() => (done = true));
    expect(watch.seen(true, confirming)).toBeNull();
    await Promise.resolve();
    expect(done).toBe(false);

    expect(watch.seen(false, confirming)).toBeNull();
    await gone;
    expect(done).toBe(true);
  });

  test("waiting for the preview to go gives up after a while", async () => {
    vi.useFakeTimers();
    const watch = new RemovalWatch();
    watch.seen(true, closed);
    const gone = watch.gone(2000);
    vi.advanceTimersByTime(2000);
    await gone;
    vi.useRealTimers();
  });
});
