// What the map says of a chain that nothing anchors, above its topmost card
// (D11 of #745). Rust decides which chains those are and until when they show.
import type { KeptBy } from "./bindings";

/** What a chain kept by `by` says at `now` (UTC ms). */
export function keptText(by: KeptBy, now: number): string {
  switch (by.kind) {
    case "Panel":
      return "Nobody here, hides once you close the panel";
    case "Route":
      return "Nobody here, shown for the route";
    case "Wait":
      return `Nobody here, hides in ${leftText(by.hides_at - now)}`;
  }
}

/** `left` ms, rounded up to minutes. */
function leftText(left: number): string {
  const minutes = Math.ceil(left / 60_000);
  return minutes > 1 ? `${minutes} min` : "less than 1 min";
}
