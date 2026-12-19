import { describe, expect, test, vi } from "vitest";
import type { PastePreview, PresenceEntry, RemovalPreview } from "./bindings";
import {
  chosenAlternative,
  removalHeadline,
  removalNotes,
  removalQuestion,
  RemovalWatch,
  sameTrigger,
  sparingLabel,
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
    systems: [B, C],
    connections: [`${A}:${B}`, `${B}:${C}`],
    lone_pins: [],
    keep: null,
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

describe("removalHeadline", () => {
  test("counts what goes, naming the signature and where it leads", () => {
    expect(removalHeadline(preview(), nameOf)).toBe(
      "Removing ABC-123 (to J150401) hides 2 systems and 2 connections",
    );
    expect(
      removalHeadline(preview({ systems: [B], connections: [`${A}:${B}`] }), nameOf),
    ).toBe("Removing ABC-123 (to J150401) hides 1 system and 1 connection");
  });

  test("an empty set takes only the connection", () => {
    expect(
      removalHeadline(preview({ systems: [], connections: [`${A}:${B}`] }), nameOf),
    ).toBe("Removing ABC-123 (to J150401) takes only the connection to J150401");
  });

  test("a connection with no signature is named by its ends", () => {
    expect(removalHeadline(preview({ sig_id: null }), nameOf)).toBe(
      "Removing J123555 ↔ J150401 hides 2 systems and 2 connections",
    );
  });

  test("with no home reached, it asks which end to keep until one is chosen", () => {
    const asking = preview({
      systems: [],
      connections: [`${A}:${B}`],
      keep: { ends: [A, B], kept: null },
    });
    expect(removalHeadline(asking, nameOf)).toBe(
      "Neither J123555 nor J150401 reaches a home: keep which end?",
    );
    const keepingA = preview({ keep: { ends: [A, B], kept: A } });
    expect(removalHeadline(keepingA, nameOf)).toBe(
      "Removing ABC-123 (to J150401) hides 2 systems and 2 connections",
    );
  });
});

describe("correcting a founding signature", () => {
  test("re-pointing names where it will lead and counts what goes", () => {
    expect(removalHeadline(preview({ repoint: { to: P, to_name: "J222914" } }), nameOf)).toBe(
      "Pointing ABC-123 at J222914 instead of J150401 hides 2 systems and 2 connections",
    );
    expect(
      removalHeadline(
        preview({ systems: [], connections: [`${A}:${B}`], repoint: { to: P, to_name: "J222914" } }),
        nameOf,
      ),
    ).toBe("Pointing ABC-123 at J222914 instead of J150401 takes only the connection to J150401");
  });

  test("names a new system that isn't on the map yet", () => {
    const Q = 5;
    expect(
      removalHeadline(preview({ repoint: { to: Q, to_name: "Amarr" } }), nameOf),
    ).toBe("Pointing ABC-123 at Amarr instead of J150401 hides 2 systems and 2 connections");
  });

  test("choosing Unknown sets it back to unknown", () => {
    expect(removalHeadline(preview({ repoint: { to: null, to_name: null } }), nameOf)).toBe(
      "Setting ABC-123 (to J150401) back to unknown hides 2 systems and 2 connections",
    );
  });
});

describe("a paste's Remove", () => {
  const paste: PastePreview = {
    missing: ["AAA-111", "BBB-222", "CCC-333"],
    sparing: ["AAA-111", "CCC-333"],
    going: ["AAA-111", "BBB-222", "CCC-333"],
    scope: "All",
  };

  test("counts the missing signatures going and what they take together", () => {
    expect(removalHeadline(preview({ sig_id: null, paste }), nameOf)).toBe(
      "Removing 3 missing signatures in J123555 hides 2 systems and 2 connections",
    );
  });

  test("removing only those that take no systems takes no systems", () => {
    const only = preview({
      sig_id: null,
      systems: [],
      connections: [`${A}:${B}`],
      paste: { ...paste, going: ["AAA-111", "CCC-333"], scope: "OnlySparing" },
    });
    expect(removalHeadline(only, nameOf)).toBe(
      "Removing 2 missing signatures in J123555 takes no systems, only 1 connection",
    );
  });

  test("one claimed signature reads as its ×", () => {
    const one = preview({
      paste: { missing: ["ABC-123"], sparing: null, going: ["ABC-123"], scope: "All" },
    });
    expect(removalHeadline(one, nameOf)).toBe(
      "Removing ABC-123 (to J150401) hides 2 systems and 2 connections",
    );
  });

  test("the second button names those that take no systems, if any", () => {
    expect(sparingLabel(paste)).toBe("Only the 2 taking no systems");
    expect(sparingLabel({ ...paste, sparing: ["AAA-111"] })).toBe(
      "Only AAA-111, taking no systems",
    );
    expect(sparingLabel({ ...paste, sparing: null })).toBeNull();
    expect(sparingLabel(null)).toBeNull();
  });
});

describe("removalNotes", () => {
  test("lists pins left alone and characters inside what goes", () => {
    const notes = removalNotes(preview({ lone_pins: [P] }), nameOf, [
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
    const q = ask(preview({ lone_pins: [P] }));
    expect(q.message).toBe("Remove 2 systems?");
    expect(q.detail).toBe(
      "Removing ABC-123 (to J150401) hides 2 systems and 2 connections. J222914 stays alone, pinned.",
    );
    expect(q.verb).toBe("Remove");
    expect(q.chips).toEqual([]);
    expect(q.chosen).toBe("Remove");
  });

  test("a removal taking no system names the signature, or else the connection", () => {
    const only = { systems: [], connections: [`${A}:${B}`] };
    expect(ask(preview(only)).message).toBe("Remove ABC-123?");
    expect(ask(preview({ ...only, sig_id: null })).message).toBe(
      "Remove the connection to J150401?",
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

  test("with no home reached, Keep chips choose the end and nothing is chosen at first", () => {
    const asked = ask(preview({ keep: { ends: [A, B], kept: null }, systems: [] }));
    expect(asked.message).toBe("Remove J123555 ↔ J150401?");
    expect(asked.detail).toBe("Neither end reaches a home: keep one.");
    expect(asked.chips).toEqual([
      { label: "Keep J123555", choice: { Keep: A } },
      { label: "Keep J150401", choice: { Keep: B } },
    ]);
    expect(asked.chosen).toBeNull();

    const kept = ask(preview({ keep: { ends: [A, B], kept: A } }));
    expect(kept.chosen).toEqual({ Keep: A });
    expect(kept.message).toBe("Remove 2 systems?");
    expect(kept.verb).toBe("Remove");
  });

  test("a paste offer that splits has its two chips, following the previewed scope", () => {
    const paste = (scope: PastePreview["scope"]): PastePreview => ({
      missing: ["ABC-123", "DEF-456"],
      sparing: ["DEF-456"],
      going: scope === "All" ? ["ABC-123", "DEF-456"] : ["DEF-456"],
      scope,
    });
    const all = ask(preview({ sig_id: null, paste: paste("All") }));
    expect(all.chips).toEqual([
      { label: "All missing", choice: { Paste: "All" } },
      { label: "Only DEF-456, taking no systems", choice: { Paste: "OnlySparing" } },
    ]);
    expect(all.chosen).toEqual({ Paste: "All" });
    const only = ask(
      preview({ sig_id: null, systems: [], connections: [], paste: paste("OnlySparing") }),
    );
    expect(only.chosen).toEqual({ Paste: "OnlySparing" });
    expect(only.message).toBe("Remove 1 missing signature?");
  });

  test("a paste offer with no split has no chips", () => {
    const p = preview({
      sig_id: null,
      paste: { missing: ["ABC-123"], sparing: null, going: ["ABC-123"], scope: "All" },
    });
    expect(ask(p).chips).toEqual([]);
    expect(ask(p).chosen).toBe("Remove");
  });
});

describe("chosenAlternative", () => {
  const keep = removalQuestion(preview({ keep: { ends: [A, B], kept: A } }), nameOf, []);

  test("a chip picked here wins over the preview until the preview catches up", () => {
    expect(chosenAlternative(keep, { Keep: B })).toEqual({ Keep: B });
    expect(chosenAlternative(keep, null)).toEqual({ Keep: A });
  });

  test("a pick the question no longer offers is dropped", () => {
    expect(chosenAlternative(keep, { Paste: "All" })).toEqual({ Keep: A });
    const plain = removalQuestion(preview(), nameOf, []);
    expect(chosenAlternative(plain, { Keep: B })).toBe("Remove");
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
