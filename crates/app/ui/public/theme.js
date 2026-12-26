// Applies the saved theme (src/lib/theme.ts) before the first paint, so the
// window doesn't flash the other one. A plain script: the app's own is a
// module, which runs only after the page may have been painted. A file, as
// the CSP allows no inline script.
try {
  const saved = localStorage.getItem("polarized.theme");
  if (saved === "light" || saved === "dark") document.documentElement.dataset.theme = saved;
} catch {
  // Storage is blocked: the theme follows the system.
}
