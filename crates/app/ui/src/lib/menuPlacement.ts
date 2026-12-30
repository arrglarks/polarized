// Where a top bar menu goes: under its toggle, moved left as far as it must
// to stay in the window, and no taller than the room below, where it
// scrolls. The bar wraps when text is large or the window small, so a toggle
// may be anywhere along it.

/** Between a menu and its toggle. */
export const GAP = 4;
/** Between a menu and the edges of the window. */
export const MARGIN = 8;

/** Where in the window a menu goes that opens under `toggle`. */
export function placeMenu(
  toggle: { left: number; bottom: number },
  menuWidth: number,
  viewport: { width: number; height: number },
): { left: number; top: number; maxHeight: number } {
  const top = toggle.bottom + GAP;
  return {
    left: Math.max(MARGIN, Math.min(toggle.left, viewport.width - MARGIN - menuWidth)),
    top,
    maxHeight: Math.max(0, viewport.height - MARGIN - top),
  };
}

/**
 * Places `menu`, whose position is fixed, under its toggle as it opens, and
 * again when the window or the text size changes. It stays put when only the
 * toggle moves, as when a button before it gets wider: a click meant for
 * something in the menu would miss it (#713). Use it with `{@attach}`.
 */
export function underToggle(menu: HTMLElement): () => void {
  const disclosure = menu.parentElement!;
  let placedFor = "";
  const place = () => {
    const { innerWidth: width, innerHeight: height } = window;
    const textSize = getComputedStyle(document.documentElement).fontSize;
    const now = `${width} ${height} ${textSize}`;
    if (now === placedFor) return;
    placedFor = now;
    const { left, top, maxHeight } = placeMenu(disclosure.getBoundingClientRect(), menu.offsetWidth, {
      width,
      height,
    });
    menu.style.left = `${left}px`;
    menu.style.top = `${top}px`;
    menu.style.maxHeight = `${maxHeight}px`;
  };
  place();
  // The toggle's size changes with the text's.
  const resized = new ResizeObserver(place);
  resized.observe(disclosure);
  window.addEventListener("resize", place);
  return () => {
    resized.disconnect();
    window.removeEventListener("resize", place);
  };
}
