import { expect, test } from "vitest";
import { FIT_VIEW, Viewports } from "./viewports";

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
