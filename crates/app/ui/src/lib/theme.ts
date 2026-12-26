// The theme, a setting (GLOSSARY.md): the light or dark colours, or
// whichever the operating system uses (#574). A picked theme is the root
// element's `data-theme`; without one, app.css follows the system by itself.
// Svelte Flow's own styles go by the same attribute and values, so the map's
// controls follow a pick too: don't rename them.
// `public/theme.js` applies what is saved when the app starts.

import { Choice } from "./choice.svelte";

export type Theme = "system" | "light" | "dark";

export const theme = new Choice<Theme>(
  {
    key: "polarized.theme",
    label: "Theme",
    options: [
      { value: "system", label: "System" },
      { value: "light", label: "Light" },
      { value: "dark", label: "Dark" },
    ],
    initial: "system",
  },
  { onChange: apply },
);

function apply(): void {
  const { dataset } = document.documentElement;
  if (theme.value === "system") delete dataset.theme;
  else dataset.theme = theme.value;
}
