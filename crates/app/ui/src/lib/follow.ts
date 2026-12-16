// The map controls' "centre on my character" button (#271). Rust names
// the followed character, the one the selected system follows; the button
// only pans to its card, and changes nothing else.
import type { FollowedCharacter } from "./bindings";

/** What the button centres on, or `null` when it is off, and its tooltip. */
export type CentreTarget = { node: string | null; title: string };

/**
 * The button's target: the followed character's card among `nodes`, the
 * nodes on the canvas. Rust sends `followed` only while its system is
 * shown, so a missing card is one folded into a dead-end group.
 */
export function centreTarget(
  followed: FollowedCharacter | null,
  nodes: readonly { id: string }[],
): CentreTarget {
  if (followed === null) {
    return { node: null, title: "No character to follow on this map" };
  }
  const node = String(followed.system);
  if (!nodes.some((n) => n.id === node)) {
    return { node: null, title: `${followed.name}'s system is folded into a group` };
  }
  return { node, title: `Centre on ${followed.name}` };
}
