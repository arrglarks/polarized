/**
 * The groups of a top bar menu that shows one at a time (#766, #796): what
 * its list says of each. `GroupedPanel.svelte` draws them.
 */

/** A group's current state, in a few words. */
export interface GroupValue {
  text: string;
  /** Whether something is wrong, which the user should see at once. */
  trouble: boolean;
  /** PROTOTYPE (#803): whether that is orange, not red. */
  mild?: boolean;
}

export interface PanelGroup<Id extends string> {
  readonly id: Id;
  readonly title: string;
  /** Over the group's contents, if it says more than `title`. */
  readonly heading?: string;
  /** `null` if the list says nothing of it. */
  readonly value: GroupValue | null;
}

/** The group to show: the one picked last, or the first while that one isn't
 * there. */
export function shownGroup<Id extends string>(
  groups: readonly PanelGroup<Id>[],
  picked: Id,
): Id {
  return groups.some((g) => g.id === picked) ? picked : groups[0].id;
}
