// The map controls' "centre on my character" button (#271, #730): what it
// centres on, and what a click does. Rust names the followed character, the
// one the selected system follows. When the map centres by itself is in
// `centring.svelte.ts`.
import type { FollowedCharacter } from "./bindings";
import { systemCardId, type Picture } from "./picture";

/** The followed character, and its card on the canvas. */
export type FollowedCard = { card: string; name: string };

/** What the button centres on, or why there is nothing to centre on. */
export type CentreTarget = FollowedCard | { card: null; why: string };

/**
 * What to centre on, given the `cards` on the canvas. Rust sends `followed`
 * only while its system is shown, so a missing card is one folded into a
 * dead-end group, or for a moment one that the web's next picture will bring.
 */
export function centreTarget(followed: FollowedCharacter | null, cards: Picture["cards"]): CentreTarget {
  if (followed === null) return { card: null, why: "No character to follow on this map" };
  const card = systemCardId(followed.system);
  if (!(card in cards)) return { card: null, why: `${followed.name}'s system is folded into a group` };
  return { card, name: followed.name };
}

export interface CentreButtonState {
  /** What a click does; `null` for nothing. */
  click: "centre" | "switch on" | "switch off" | null;
  /** Its tooltip and label. */
  title: string;
  pressed: boolean;
}

/** The button, with auto-centre (GLOSSARY.md) on or off. `inMiddle` is whether
 * the target's card is in the middle of the canvas, or on its way there. */
export function centreButton(
  target: CentreTarget,
  { autoCentre, inMiddle }: { autoCentre: boolean; inMiddle: boolean },
): CentreButtonState {
  if (autoCentre) {
    const title =
      target.card === null
        ? "Stop auto-centre, which is on and waiting for a character on this map"
        : `Stop keeping centred on ${target.name}`;
    return { click: "switch off", title, pressed: true };
  }
  if (target.card === null) return { click: null, title: target.why, pressed: false };
  return inMiddle
    ? { click: "switch on", title: `Keep centred on ${target.name}`, pressed: false }
    : { click: "centre", title: `Centre on ${target.name}`, pressed: false };
}
