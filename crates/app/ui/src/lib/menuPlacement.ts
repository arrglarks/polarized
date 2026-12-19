// Where a top bar menu goes: under its toggle, moved left as far as it must
// to stay in the window, and no taller than the room below, where it
// scrolls. The bar wraps when text is large or the window small, so a toggle
// may be anywhere along it.

/** Between a menu and its toggle. */
export const GAP = 4;
/** Between a menu and the edges of the window. */
export const MARGIN = 8;

/** `left` is relative to the toggle's left edge. */
export function placeMenu(
  toggle: { left: number; bottom: number },
  menuWidth: number,
  viewport: { width: number; height: number },
): { left: number; maxHeight: number } {
  const left = Math.max(MARGIN, Math.min(toggle.left, viewport.width - MARGIN - menuWidth));
  return {
    left: left - toggle.left,
    maxHeight: Math.max(0, viewport.height - MARGIN - GAP - toggle.bottom),
  };
}

/**
 * Keeps `menu`, absolutely positioned in its disclosure, placed under its
 * toggle while it shows: the window, the text size and what the bar holds
 * can all change meanwhile. Use it with `{@attach}`.
 */
export function underToggle(menu: HTMLElement): () => void {
  const disclosure = menu.parentElement!;
  const bar = menu.closest("header") ?? disclosure;
  const place = () => {
    const { left, maxHeight } = placeMenu(disclosure.getBoundingClientRect(), menu.offsetWidth, {
      width: window.innerWidth,
      height: window.innerHeight,
    });
    menu.style.left = `${left}px`;
    menu.style.maxHeight = `${maxHeight}px`;
  };
  place();
  const resized = new ResizeObserver(place);
  resized.observe(menu);
  resized.observe(bar);
  // A label that grows or a map that arrives moves the toggles after it.
  const changed = new MutationObserver(place);
  changed.observe(bar, { childList: true, characterData: true, subtree: true });
  window.addEventListener("resize", place);
  return () => {
    resized.disconnect();
    changed.disconnect();
    window.removeEventListener("resize", place);
  };
}
