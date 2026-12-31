import type { MapView } from "./bindings";

/** What a map on which nothing shows says: how to show its hidden chains, or
 * without any, how it starts. Both go by whether this member may edit homes. */
export function emptyMapHint(view: Pick<MapView, "has_hidden_chains" | "may_edit_homes">): string {
  if (view.has_hidden_chains) {
    return view.may_edit_homes
      ? "This map has hidden chains. Add a home, or pin a system in one of them, to show them."
      : "This map has hidden chains. Pin a system in one of them to show it.";
  }
  return view.may_edit_homes
    ? "Add a home to start the map, then select a system to connect it to others."
    : "This map has no home yet. Its owner or a manager has to add one.";
}
