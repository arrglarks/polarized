import { describe, expect, it } from "vitest";
import type { Destination, Destinations, RouteCounts, RouteStart } from "./bindings";
import {
  destinationsOf,
  isPrivateDestination,
  lineParts,
  lineText,
  mapWideIcon,
  mapWideToggleText,
  privateToggleText,
  startText,
} from "./destinations";

const JITA = 30000142;

function counts(space: Partial<RouteCounts>): RouteCounts {
  const entered = { high_sec: 0, low_sec: 0, null_sec: 0, j_space: 0, ...space };
  const { high_sec, low_sec, null_sec, j_space } = entered;
  return { jumps: high_sec + low_sec + null_sec + j_space, ...entered };
}

function destination(line: Partial<Destination>): Destination {
  return {
    system_id: 30002187,
    system_name: "Amarr",
    label: null,
    showing: true,
    home: true,
    map_wide: false,
    private: false,
    is_start: false,
    main: null,
    doubtful: null,
    ...line,
  };
}

const jita: RouteStart = { system_id: JITA, system_name: "Jita", character: null };

function topic(changes: Partial<Destinations> = {}): Destinations {
  return {
    map_id: "a",
    start: jita,
    preference: "Shorter",
    may_edit_map_wide: true,
    list: [],
    picked: null,
    ...changes,
  };
}

/** A line's counts of each space, as they are shown. */
const shown = (line: Partial<Destination>, changes: Partial<Destinations> = {}) =>
  lineParts(destination(line), topic(changes)).counts.map((c) => c.text);

describe("the start line", () => {
  it("says where the followed character is, with no system selected", () => {
    const start = { system_id: 30002510, system_name: "Rens", character: "Kaska Iskalar" };
    expect(startText(topic({ start }))).toBe("From Rens, where Kaska Iskalar is.");
  });

  it("says nothing about a start that is selected on the map", () => {
    expect(startText(topic())).toBeNull();
  });

  it("asks for a system with no start", () => {
    expect(startText(topic({ start: null }))).toBe("Select a system to see routes.");
  });
});

describe("a line", () => {
  it("shows the jumps, and the space the route enters", () => {
    const main = counts({ high_sec: 6, low_sec: 2, null_sec: 1, j_space: 3 });
    expect(lineParts(destination({ main }), topic())).toEqual({
      main: "12",
      doubtful: null,
      worst: "NS",
      counts: [
        { cls: "LS", text: "2", words: "2 low-sec" },
        { cls: "NS", text: "1", words: "1 null-sec" },
        { cls: "C5", text: "J3", words: "3 J-space" },
      ],
      note: null,
    });
    expect(lineText(destination({ main }), topic())).toBe(
      "Amarr, 12 jumps, 2 low-sec, 1 null-sec, 3 J-space",
    );
  });

  it("counts high-sec only where that is unwanted", () => {
    const main = counts({ high_sec: 6, low_sec: 2 });
    expect(shown({ main })).toEqual(["2"]);
    expect(shown({ main }, { preference: "Safer" })).toEqual(["2"]);
    expect(shown({ main }, { preference: "LessSecure" })).toEqual(["6", "2"]);
    expect(shown({ main: counts({ high_sec: 3 }) })).toEqual([]);
  });

  it("has a bar for the least secure space, J-space as null-sec", () => {
    const worst = (space: Partial<RouteCounts>) =>
      lineParts(destination({ main: counts(space) }), topic()).worst;
    expect(worst({ high_sec: 4 })).toBe("HS");
    expect(worst({ high_sec: 4, low_sec: 1 })).toBe("LS");
    expect(worst({ low_sec: 4, null_sec: 1 })).toBe("NS");
    expect(worst({ low_sec: 4, j_space: 1 })).toBe("NS");
  });

  it("shows a better doubtful route's jumps beside the main one's", () => {
    const line = destination({
      main: counts({ high_sec: 30 }),
      doubtful: counts({ j_space: 1 }),
    });
    const { main, doubtful, worst, counts: spaces } = lineParts(line, topic());
    expect([main, doubtful, worst, spaces]).toEqual(["30", "1", "HS", []]);
    expect(lineText(line, topic())).toBe(
      "Amarr, 30 jumps, or 1 jump through a doubtful connection",
    );
  });

  it("goes by the doubtful route where it is the only one", () => {
    const line = destination({ doubtful: counts({ low_sec: 1, j_space: 2 }) });
    const { main, doubtful, worst, counts: spaces, note } = lineParts(line, topic());
    expect([main, doubtful, worst, note]).toEqual(["–", "3", "NS", null]);
    expect(spaces.map((c) => c.text)).toEqual(["1", "J2"]);
    expect(lineText(line, topic())).toBe(
      "Amarr, 3 jumps, only through a doubtful connection, 1 low-sec, 2 J-space",
    );
  });

  it("says that you are here, or that there is no route", () => {
    const here = destination({ is_start: true, main: counts({}) });
    expect(lineParts(here, topic())).toEqual({
      main: "",
      doubtful: null,
      worst: null,
      counts: [],
      note: "you are here",
    });
    expect(lineText(here, topic())).toBe("Amarr, you are here");
    const lost = destination({});
    expect(lineParts(lost, topic())).toEqual({
      main: "–",
      doubtful: null,
      worst: null,
      counts: [],
      note: "no route",
    });
    expect(lineText(lost, topic())).toBe("Amarr, no route");
  });

  it("has only its name with no start", () => {
    const noStart = topic({ start: null });
    expect(lineParts(destination({}), noStart)).toEqual({
      main: null,
      doubtful: null,
      worst: null,
      counts: [],
      note: null,
    });
    expect(lineText(destination({ label: "Staging" }), noStart)).toBe("Amarr Staging");
  });
});

describe("a private destination", () => {
  it("is made and removed with an icon that says which", () => {
    expect(privateToggleText(destination({}))).toBe("Make Amarr a private destination");
    expect(privateToggleText(destination({ private: true }))).toBe(
      "Remove private destination Amarr",
    );
  });

  it("is told from one that is only a home, and from one that isn't listed", () => {
    const home = destination({ system_id: JITA });
    const list = [home, destination({ private: true })];
    expect(isPrivateDestination(topic({ list }), 30002187)).toBe(true);
    expect(isPrivateDestination(topic({ list }), JITA)).toBe(false);
    expect(isPrivateDestination(topic(), JITA)).toBe(false);
    expect(isPrivateDestination(null, JITA)).toBe(false);
  });
});

describe("a map-wide destination", () => {
  const icon = (line: Partial<Destination>, may_edit_map_wide: boolean) =>
    mapWideIcon(destination({ home: false, ...line }), { may_edit_map_wide });

  it("is made and removed with an icon that says which", () => {
    expect(mapWideToggleText(destination({}))).toBe("Make Amarr a map-wide destination");
    expect(mapWideToggleText(destination({ map_wide: true }))).toBe(
      "Remove map-wide destination Amarr",
    );
  });

  it("is a button on every line for whoever may edit them", () => {
    expect(icon({ map_wide: true }, true)).toBe("button");
    expect(icon({ private: true }, true)).toBe("button");
  });

  it("is a mark for others, only where it is map-wide", () => {
    expect(icon({ map_wide: true }, false)).toBe("mark");
    expect(icon({ private: true }, false)).toBeNull();
  });

  it("is nothing on a home, which can't be added", () => {
    expect(icon({ home: true }, true)).toBeNull();
    expect(icon({ home: true, private: true }, false)).toBeNull();
  });
});

it("shows nothing of another map's destinations", () => {
  expect(destinationsOf(topic(), "a")).toEqual(topic());
  expect(destinationsOf(topic(), "b")).toBeNull();
  expect(destinationsOf(null, "a")).toBeNull();
});
