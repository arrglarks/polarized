import { describe, expect, it } from "vitest";
import type { FullRoute, RouteEntry } from "./bindings";
import { routeMarks } from "./routeMarks";

const gate: RouteEntry = { kind: "Gate" };
const hole = (id: string): RouteEntry => ({
  kind: "Connection",
  id,
  sig_id: null,
  size: null,
  mass: null,
  doubtful: false,
  estimate: null,
});

/** A route through systems named by letter, the first being the start. Its
 * IDs are their places in the alphabet. */
function route(start: string, ...steps: [RouteEntry, string][]): FullRoute {
  const system = (name: string, entered: RouteEntry | null) => ({
    system_id: name.charCodeAt(0) - 64,
    system_name: name,
    region: null,
    security: null,
    class: null,
    space: "NullSec" as const,
    entered,
  });
  const systems = [system(start, null), ...steps.map(([by, name]) => system(name, by))];
  return { systems, notes: [] };
}

/** The cards of a map with these systems. */
const cards =
  (names: string) =>
  (system: number): string | null =>
    names.includes(String.fromCharCode(64 + system)) ? String(system) : null;

const tags = (r: FullRoute, onMap: string) =>
  Object.fromEntries(routeMarks(r, null, cards(onMap)).exits);

describe("exit tags", () => {
  it("name the destination, when the route doesn't come back to the map", () => {
    const r = route("A", [hole("A:B"), "B"], [gate, "C"], [gate, "D"], [gate, "E"]);
    expect(tags(r, "AB")).toEqual({ 2: ["3 gates → E"] });
  });

  it("name the next system with a card, on the way or at the end", () => {
    const back = route("A", [gate, "B"], [gate, "C"], [hole("C:D"), "D"], [gate, "E"]);
    expect(tags(back, "ACDE")).toEqual({ 1: ["2 gates → C"], 4: ["1 gate → E"] });
  });

  it("are one per gate between systems that all have cards", () => {
    expect(tags(route("A", [gate, "B"], [gate, "C"]), "ABC")).toEqual({
      1: ["1 gate → B"],
      2: ["1 gate → C"],
    });
  });

  it("aren't there while the route goes through connections only", () => {
    expect(tags(route("A", [hole("A:B"), "B"], [hole("B:C"), "C"]), "ABC")).toEqual({});
  });

  it("leave out the way to the map from a start off it", () => {
    const r = route("A", [gate, "B"], [gate, "C"], [gate, "D"]);
    expect(tags(r, "C")).toEqual({ 3: ["1 gate → D"] });
  });
});

describe("the route on the map", () => {
  it("is its connections, and those of its systems that have cards", () => {
    const r = route("A", [hole("A:B"), "B"], [gate, "C"], [gate, "D"]);
    const marks = routeMarks(r, null, cards("ABDE"));
    expect([...marks.cards]).toEqual(["1", "2", "4"]);
    // With the card it is flown to.
    expect(marks.lines.get("A:B")).toBe("2");
    expect(marks.pointed).toBeNull();
  });

  it("points at a system's card, if it has one", () => {
    const r = route("A", [gate, "B"], [gate, "C"]);
    expect(routeMarks(r, 3, cards("AC")).pointed).toBe("3");
    expect(routeMarks(r, 2, cards("AC")).pointed).toBeNull();
  });

  it("goes to a group card for the systems folded into it", () => {
    // C and D are dead ends of the hub B.
    const folded = (system: number) =>
      system === 3 || system === 4 ? "group:2" : cards("AB")(system);
    const r = route("A", [hole("A:B"), "B"], [hole("B:C"), "C"], [gate, "D"], [gate, "E"]);
    const marks = routeMarks(r, 3, folded);
    expect([...marks.cards]).toEqual(["1", "2", "group:2"]);
    expect(marks.lines.get("group:2")).toBe("group:2");
    expect(marks.pointed).toBe("group:2");
    expect(marks.exits.get("group:2")).toEqual(["1 gate → D", "1 gate → E"]);
  });

  it("is nothing with no route", () => {
    const marks = routeMarks(null, null, cards("AB"));
    expect([marks.cards.size, marks.lines.size, marks.exits.size]).toEqual([0, 0, 0]);
  });
});
