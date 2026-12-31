import { expect, test } from "vitest";
import { centredOn, FIT_VIEW, held, inHand, keepGrab, PannedView, Viewports } from "./viewports";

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

test("a view that moves along with a card keeps it where it is on screen, and never zooms", () => {
  // The card goes from 100, 40 on the map to 160, 20.
  const view = new PannedView({ x: -290, y: 7, zoom: 0.5 }, 330).movedBy({ x: 60, y: -20 });
  expect(view.at(330)).toEqual({ x: -320, y: 17, zoom: 0.5 });
  expect(view.at(0)).toEqual({ x: 10, y: 17, zoom: 0.5 });
});

test("the middle of the canvas is a point on the map", () => {
  const view = new PannedView({ x: 40, y: 7, zoom: 0.5 });
  expect(view.middle({ width: 1000, height: 600 }, 0)).toEqual({ x: 920, y: 586 });
  // A panel 330 px wide on the left leaves a canvas of 670 px.
  expect(view.middle({ width: 670, height: 600 }, 330)).toEqual({ x: 1250, y: 586 });
});

test("the user moves the map while they drag or pinch it, turn the wheel or a button's pan runs", () => {
  expect(inHand(null)).toBe(false);
  expect(inHand({})).toBe(false);
  const mouse: [[number, number]] = [[500, 80]];
  // Pressed, as in a click, but not moved.
  expect(inHand({ __zooming: { mouse } })).toBe(false);
  expect(inHand({ __zooming: { mouse, moved: true } })).toBe(true);
  expect(inHand({ __zooming: { mouse, wheel: 12 } })).toBe(true);
  expect(inHand({ __zooming: { touch0: mouse } })).toBe(true);
  expect(inHand({ __transition: { 3: {} } })).toBe(true);
});

test("a card is centred on the canvas there is, at the zoom asked for", () => {
  // The middle of a card at 100, 40 on the map is at 184, 72.
  const viewport = centredOn({ x: 100, y: 40 }, { width: 1000, height: 600 }, 0.5);
  expect(viewport).toEqual({ x: 408, y: 264, zoom: 0.5 });
});

test("the user holds the map from a press on, and while the wheel turns", () => {
  expect(held({ __zooming: { mouse: [[1, 2]] } })).toBe(true);
  expect(held({ __zooming: { touch0: [[1, 2]] } })).toBe(true);
  expect(held({ __zooming: { mouse: [[1, 2]], wheel: 7 } })).toBe(true);
  // A pan that runs by itself has no hand on it.
  expect(held({ __transition: {} })).toBe(false);
  expect(held({})).toBe(false);
  expect(held(null)).toBe(false);
});
