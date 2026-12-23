import { expect, test } from "vitest";
import { FIT_VIEW, keepGrab, PannedView, Viewports } from "./viewports";

test("each map keeps its own pan and zoom", () => {
  const viewports = new Viewports();
  expect(viewports.get("a")).toBeUndefined();

  viewports.remember("a", { x: 10, y: 20, zoom: 0.5 });
  viewports.remember("b", { x: -5, y: 0, zoom: 1.5 });
  viewports.remember("a", { x: 30, y: 40, zoom: 0.75 });

  expect(viewports.get("a")).toEqual({ x: 30, y: 40, zoom: 0.75 });
  expect(viewports.get("b")).toEqual({ x: -5, y: 0, zoom: 1.5 });
});

test("fitting never zooms in past 1:1, so a one-system map isn't blown up", () => {
  expect(FIT_VIEW.maxZoom).toBe(1);
});

test("a canvas that starts further in shows every card where it was on screen", () => {
  // A card at flow x 100 is drawn at 40 + 100 * 0.5 = 90 px into the map area.
  const view = new PannedView({ x: 40, y: 7, zoom: 0.5 });
  expect(view.at(0)).toEqual({ x: 40, y: 7, zoom: 0.5 });
  // Behind a panel 330 px wide, that is 240 px left of the canvas's edge.
  expect(view.at(330)).toEqual({ x: -290, y: 7, zoom: 0.5 });
});

test("a pan made beside a left panel is remembered without the panel", () => {
  const view = new PannedView({ x: -290, y: 7, zoom: 0.5 }, 330);
  expect(view.at(0)).toEqual({ x: 40, y: 7, zoom: 0.5 });
  expect(view.at(240)).toEqual({ x: -200, y: 7, zoom: 0.5 });
});

test("a viewport comes back exactly as it was set, so it never counts as a move", () => {
  const set = { x: 0.1 + 0.2, y: 1 / 3, zoom: 0.7 };
  expect(new PannedView(set, 331).at(331)).toBe(set);
});

test("a pan in progress has its pointer measured from where the canvas starts now", () => {
  const surface = { __zooming: { mouse: [[500, 80], [1, 2]] as [[number, number], unknown] } };
  keepGrab(surface, 330);
  expect(surface.__zooming.mouse).toEqual([[170, 80], [1, 2]]);
  keepGrab(surface, -330);
  expect(surface.__zooming.mouse).toEqual([[500, 80], [1, 2]]);
  // With nothing being panned, or no canvas, there is nothing to do.
  keepGrab({}, 330);
  keepGrab(null, 330);
});
