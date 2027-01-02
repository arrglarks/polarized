// A setting (GLOSSARY.md) with a few named options, on this installation
// only: picked in the Settings panel, or for auto-centre with the map's own
// button, applied at once and kept across restarts, as text size is
// (`textSize.ts`).

import { browserStorage, type UiStorage } from "./uiStorage";

export interface ChoiceSetting<T extends string> {
  /** What it is saved under. */
  readonly key: string;
  /** Its label, in the Settings panel if it is there. */
  readonly label: string;
  /** Its accessible name, with `label` in it, if `label` needs the name of
   * the group it is in to make sense. */
  readonly name?: string;
  readonly options: readonly { readonly value: T; readonly label: string }[];
  /** What it is until the user picks, or if what is saved isn't an option. */
  readonly initial: T;
}

/** The options of a setting that is on or off. */
export const ON_OFF = [
  { value: "on", label: "On" },
  { value: "off", label: "Off" },
] as const;
export type OnOff = (typeof ON_OFF)[number]["value"];

/** What Settings shows of a setting with named options, whether the UI or
 * Rust keeps it. */
export type ShownSetting<T extends string> = Pick<ChoiceSetting<T>, "label" | "name" | "options">;

/** The label of the option `value`. */
export function optionLabel<T extends string>({ options }: ShownSetting<T>, value: T): string {
  return options.find((o) => o.value === value)!.label;
}

/** A `ChoiceSetting` and what is picked, which is reactive. */
export class Choice<T extends string> {
  readonly setting: ChoiceSetting<T>;
  readonly #storage: UiStorage | null;
  readonly #onChange: () => void;
  #value: T;

  constructor(
    setting: ChoiceSetting<T>,
    {
      storage = browserStorage(),
      onChange = () => {},
    }: { storage?: UiStorage | null; onChange?: () => void } = {},
  ) {
    this.setting = setting;
    this.#storage = storage;
    this.#onChange = onChange;
    this.#value = $state(this.#load());
  }

  get value(): T {
    return this.#value;
  }

  pick(value: T): void {
    if (value === this.#value) return;
    this.#value = value;
    try {
      this.#storage?.setItem(this.setting.key, value);
    } catch {
      // Not remembered; it still applies for this session.
    }
    this.#onChange();
  }

  #load(): T {
    const { key, options, initial } = this.setting;
    try {
      const saved = this.#storage?.getItem(key);
      return options.find((o) => o.value === saved)?.value ?? initial;
    } catch {
      return initial;
    }
  }
}
