// Where a top bar menu goes: under its toggle, moved left as far as it must
// to stay in the window, and no taller than the room below, where it
// scrolls. The bar wraps when text is large or the window small, so a toggle
// may be anywhere along it, with a row below, which the menu leaves clear.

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

/** The bottom of the toggle's row, or of the bar's last row, `lastRow`, when
 * that is another one. Controls in one row differ in height by a little. */
export function clearOfBar(toggle: { top: number; bottom: number }, lastRow: number): number {
  return sameRow(toggle.bottom, lastRow, toggle) ? toggle.bottom : lastRow;
}

/** Whether two heights in the bar are less than half a `toggle` apart. */
function sameRow(a: number, b: number, toggle: { top: number; bottom: number }): boolean {
  return Math.abs(a - b) < (toggle.bottom - toggle.top) / 2;
}

/**
 * Places `menu`, whose position is fixed, under its toggle as it opens, and
 * again when the window, the text size or its own width changes, or when the
 * bar wraps or unwraps, as the menu would cover it (#716). It stays put when the toggle
 * only moves along its row, as when a button before it gets wider: a click
 * meant for something in the menu would miss it (#713). Use it with
 * `{@attach}`.
 */
export function underToggle(menu: HTMLElement): () => void {
  const disclosure = menu.parentElement!;
  // The top bar, or the map's toolbar below it.
  const bar = menu.closest("header, .toolbar")!;
  let placed: { size: string; toggleTop: number; bottom: number } | null = null;
  const place = () => {
    const { innerWidth: width, innerHeight: height } = window;
    // Its width changes with what is in it: see `GroupedPanel`'s `listsOne`.
    const size = `${width} ${height} ${menu.offsetWidth} ${getComputedStyle(document.documentElement).fontSize}`;
    const toggle = disclosure.getBoundingClientRect();
    const { paddingBottom, borderBottomWidth } = getComputedStyle(bar);
    const lastRow =
      bar.getBoundingClientRect().bottom - parseFloat(paddingBottom) - parseFloat(borderBottomWidth);
    const bottom = clearOfBar(toggle, lastRow);
    if (
      placed?.size === size &&
      sameRow(placed.toggleTop, toggle.top, toggle) &&
      sameRow(placed.bottom, bottom, toggle)
    ) {
      return;
    }
    placed = { size, toggleTop: toggle.top, bottom };
    const { left, top, maxHeight } = placeMenu({ left: toggle.left, bottom }, menu.offsetWidth, {
      width,
      height,
    });
    menu.style.left = `${left}px`;
    menu.style.top = `${top}px`;
    menu.style.maxHeight = `${maxHeight}px`;
  };
  place();
  // The toggle's size changes with the text's. The toolbar moves when the top
  // bar wraps, which leaves less room for the main area it is in.
  const resized = new ResizeObserver(place);
  resized.observe(disclosure);
  resized.observe(menu);
  resized.observe(menu.closest("main") ?? bar);
  // A label that grows or a map that arrives can wrap the bar. Its height
  // may stay the same: the toggle can join a second row that is there already.
  const changed = new MutationObserver(place);
  changed.observe(bar, { childList: true, characterData: true, subtree: true });
  window.addEventListener("resize", place);
  return () => {
    resized.disconnect();
    changed.disconnect();
    window.removeEventListener("resize", place);
  };
}
