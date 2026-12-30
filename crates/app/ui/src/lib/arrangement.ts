// How the main view is arranged (#447): settings (GLOSSARY.md), each on its
// own. The defaults are how it looked before there was a choice.

import { Choice } from "./choice.svelte";
import type { TreeDirection } from "./layout";
import { viewports } from "./viewports";

/** The side of the map the System, Connection and Unknown panels show on. */
export type PanelSide = "left" | "right";

/** The corner of the map area, or of the window when no map shows, that the
 * signature prompts, the notices and the undo toast stack up in. */
export type Corner = "top-left" | "top-right" | "bottom-left" | "bottom-right";

export const panelSide = new Choice<PanelSide>({
  key: "polarized.panelSide",
  label: "Side panel",
  options: [
    { value: "left", label: "Left" },
    { value: "right", label: "Right" },
  ],
  initial: "right",
});

export const notificationCorner = new Choice<Corner>({
  key: "polarized.notificationCorner",
  label: "Notifications",
  options: [
    { value: "top-left", label: "Top left" },
    { value: "top-right", label: "Top right" },
    { value: "bottom-left", label: "Bottom left" },
    { value: "bottom-right", label: "Bottom right" },
  ],
  initial: "bottom-right",
});

/** How the map is laid out (GLOSSARY "Layout"). */
export type MapLayout = "tree" | "web";

/** The chosen layout (#688 D53). Changing it or the tree direction arranges
 * every map anew, so each is fitted to the window again when it next shows
 * (`viewports.ts`). */
export const mapLayout = new Choice<MapLayout>(
  {
    key: "polarized.layout",
    label: "Layout",
    options: [
      { value: "tree", label: "Tree" },
      { value: "web", label: "Web" },
    ],
    initial: "tree",
  },
  { onChange: () => viewports.forgetAll() },
);

/** Which way the tree grows. The web has no direction, so the Settings panel
 * shows it for the tree only (#688 D54). */
export const treeDirection = new Choice<TreeDirection>(
  {
    key: "polarized.treeDirection",
    label: "Tree direction",
    options: [
      { value: "left-to-right", label: "Left to right" },
      { value: "top-to-bottom", label: "Top to bottom" },
    ],
    initial: "left-to-right",
  },
  { onChange: () => viewports.forgetAll() },
);
