// PROTOTYPE, throwaway: what CharactersMenu.svelte does today, out of its
// markup, so that three layouts can share it.
import { onMount, tick } from "svelte";
import {
  commands,
  events,
  type CharacterEntry,
  type Characters,
  type LoginPhase,
  type Maps,
} from "../lib/bindings";
import { clock, useClock } from "../lib/clock.svelte";
import {
  loginText,
  switchNote,
  switchQuestion,
  switchRows,
  type SwitchNote,
  type SwitchQuestion,
  type SwitchRow,
} from "../lib/characters";
import { isCommandError } from "../lib/errors";
import { subscribe } from "../lib/topic";
import { browser } from "./fakeRust";
import { characterHealth, charactersHealth, unusedMaps } from "./health";

export type Pending = { kind: "checking" } | { kind: "browser" } | SwitchNote;
export const key = (id: number, mapId: string) => `${id}:${mapId}`;

export class Model {
  characters = $state.raw<Characters | null>(null);
  maps = $state.raw<Maps | null>(null);
  questions = $state.raw<Record<string, SwitchQuestion>>({});
  pending = $state.raw<Record<string, Pending>>({});
  renewing = $state.raw<number[]>([]);
  askers: Record<string, { open(): void }> = {};
  /** The character that has just logged in, for a layout to pick. */
  arrived = $state<number | null>(null);
  #loggingIn = $state(false);
  #lastPhase = $state<LoginPhase | null>(null);

  list = $derived(this.characters?.characters ?? []);
  mapList = $derived(this.maps?.maps ?? []);
  /** Maps with no character on, as far as they count. */
  unused = $derived(unusedMaps(this.list, this.mapList));
  health = $derived(charactersHealth(this.list, this.mapList, clock.now));
  phase = $derived(
    this.characters?.login ?? (this.#loggingIn ? (this.#lastPhase ?? "WaitingForBrowser") : null),
  );
  login = $derived(loginText(this.phase));

  constructor() {
    onMount(() => {
      const stops = [
        subscribe(events.characters, commands.getCharacters, (v) => {
          this.characters = v;
          if (v.login !== null) this.#lastPhase = v.login;
        }),
        subscribe(events.maps, commands.getMaps, (v) => (this.maps = v)),
        useClock(),
      ];
      return () => stops.forEach((stop) => stop());
    });
  }

  rows = (c: CharacterEntry): SwitchRow[] => switchRows(c.switches, this.mapList);

  #setPending(k: string, value: Pending | null) {
    const { [k]: _, ...rest } = this.pending;
    this.pending = value ? { ...rest, [k]: value } : rest;
  }

  async #logIn(): Promise<boolean> {
    this.#lastPhase = null;
    this.#loggingIn = true;
    try {
      this.arrived = (await commands.loginCharacter()).character_id;
      return true;
    } catch (e) {
      if (!(isCommandError(e) && e.kind === "Cancelled")) console.error(e);
      return false;
    } finally {
      this.#loggingIn = false;
    }
  }

  logInNew = () => this.#logIn();
  cancelLogin = () => commands.cancelLogin();

  async renew(id: number) {
    browser.picks = id;
    this.renewing = [...this.renewing, id];
    await this.#logIn();
    this.renewing = this.renewing.filter((r) => r !== id);
  }

  async setSwitch(id: number, row: SwitchRow, on: boolean) {
    const k = key(id, row.mapId);
    this.#setPending(k, row.gated && on ? { kind: "checking" } : null);
    const outcome = await commands.setCharacterSwitch(id, row.mapId, on);
    this.#setPending(k, switchNote(outcome));
    const question = switchQuestion(outcome);
    if (!question) return;
    this.questions = { ...this.questions, [k]: question };
    await tick();
    this.askers[k]?.open();
  }

  confirm(id: number, row: SwitchRow): Promise<unknown> {
    switch (this.questions[key(id, row.mapId)].kind) {
      case "share":
        return commands.confirmSharedCharacters();
      case "login":
        void this.#logInThenSwitch(id, row);
        return Promise.resolve();
      case "lastOff":
        return commands.switchOffLastCharacter(id, row.mapId);
    }
  }

  answered(id: number, row: SwitchRow) {
    if (this.questions[key(id, row.mapId)].kind === "share") void this.setSwitch(id, row, true);
  }

  async #logInThenSwitch(id: number, row: SwitchRow) {
    const k = key(id, row.mapId);
    this.#setPending(k, { kind: "browser" });
    browser.picks = id;
    const loggedIn = await this.#logIn();
    if (this.pending[k]?.kind !== "browser") return;
    if (loggedIn) await this.setSwitch(id, row, true);
    else this.#setPending(k, null);
  }
}

/** A character's state for a list: its words, and red or orange. */
export function shortStatus(c: CharacterEntry): { text: string; trouble: boolean; mild: boolean } {
  const { level, text } = characterHealth(c, clock.now);
  return { text, trouble: level !== "ok", mild: level === "trouble" };
}

export const troubled = (c: CharacterEntry) => characterHealth(c, clock.now).level !== "ok";
