<script lang="ts">
  // The top bar's Characters menu, with a character at a time (#803,
  // `GroupedPanel`): its status and login, the maps its jumps go into, and
  // what their other members see of it. Its button's colour says how all of
  // them are (`charactersHealth`).
  import { onMount, tick, untrack } from "svelte";
  import {
    commands,
    events,
    type CharacterEntry,
    type CharacterId,
    type Characters,
    type LoginPhase,
    type Maps,
    type PresenceShown,
    type ShipShown,
  } from "./bindings";
  import { changeAtOnce, switchAtOnce } from "./atOnce";
  import { clock, useClock } from "./clock.svelte";
  import {
    characterGroups,
    characterHealth,
    charactersHealth,
    checkMark,
    checkingText,
    gatingLoginText,
    loginText,
    logoutQuestion,
    mapsWithoutCharacter,
    mapWithoutCharacterText,
    othersSeeText,
    pickedAfter,
    statusText,
    switchNote,
    switchQuestion,
    switchRows,
    type SwitchNote,
    type SwitchQuestion,
    type SwitchRow,
  } from "./characters";
  import CharactersButton from "./CharactersButton.svelte";
  import DisclosureMenu from "./DisclosureMenu.svelte";
  import { isCommandError } from "./errors";
  import { jumpSourceText } from "./eveLogs";
  import FollowUpQuestion from "./FollowUpQuestion.svelte";
  import GroupedPanel from "./GroupedPanel.svelte";
  import type { Health } from "./health";
  import { keepFocusAfter } from "./leavingControl.svelte";
  import { subscribe } from "./topic";
  import { verdictTitle } from "./verdict";

  let { onError }: { onError: (e: unknown) => void } = $props();

  let characters = $state.raw<Characters | null>(null);
  let maps = $state.raw<Maps | null>(null);
  let loggingIn = $state(false);
  let loginBox = $state<HTMLDivElement>();
  let details = $state<HTMLDivElement>();
  /** The character that shows, by its group's ID, also when the menu opens
   * again. `""` without any. */
  let picked = $state("");
  /** One that has just logged in, until it is listed. */
  let arriving: CharacterId | null = null;

  /** Each switch row's question, by `character:map`: what Rust last asked. */
  let questions = $state.raw<Record<string, SwitchQuestion>>({});
  /** Each switch row's follow-up question, to open it once Rust asks. */
  const askers: Record<string, { open(): void } | null> = {};
  /** By character, by its group's ID: the switch row whose question waits
   * until the character shows. Opened unseen, it would cancel one that
   * shows (ADR 0016 rule 15). */
  let waiting = $state.raw<Record<string, string>>({});

  /**
   * A gated switch row's state while it is worked on, by `character:map`:
   * being checked, its character's login open in the browser, or what Rust
   * said.
   */
  type Pending = { kind: "checking" } | { kind: "browser" } | SwitchNote;
  let pending = $state.raw<Record<string, Pending>>({});
  const key = (id: CharacterId, mapId: string) => `${id}:${mapId}`;
  function setPending(id: CharacterId, mapId: string, value: Pending | null) {
    const next = { ...pending };
    if (value === null) delete next[key(id, mapId)];
    else next[key(id, mapId)] = value;
    pending = next;
  }

  const list = $derived(characters?.characters ?? []);
  const mapList = $derived(maps?.maps ?? []);
  const gatedWithoutCharacter = $derived(characters?.gated_maps_without_character ?? []);
  const unused = $derived(mapsWithoutCharacter(list, mapList, gatedWithoutCharacter));
  const groups = $derived(characterGroups(list, clock.now, Object.keys(waiting)));
  const health: Health = $derived(
    characters
      ? charactersHealth(list, mapList, gatedWithoutCharacter, clock.now)
      : { level: "ok", text: "loading" },
  );
  /** Characters whose new login, asked for in their details, is in the browser. */
  let renewing = $state.raw<CharacterId[]>([]);
  /** The last phase the topic showed for the login this menu started. */
  let lastPhase = $state<LoginPhase | null>(null);
  // The topic says how far the login has got. Before its first push, a login
  // just started is waiting for the browser; after its last, it's still
  // finishing until the command returns, so the last phase stays up.
  const phase = $derived(
    characters?.login ?? (loggingIn ? (lastPhase ?? "WaitingForBrowser") : null),
  );
  const loginLabels = $derived(loginText(phase));

  onMount(() => {
    const stop = subscribe(
      events.characters,
      commands.getCharacters,
      (v) => {
        picked = pickedAfter(list, v.characters, picked);
        characters = v;
        pickArriving();
        if (v.login !== null) lastPhase = v.login;
      },
      onError,
    );
    const stopMaps = subscribe(events.maps, commands.getMaps, (v) => (maps = v), onError);
    // Retry countdowns run on the shared tick, so time alone never needs a
    // push.
    const stopClock = useClock();
    return () => {
      stop();
      stopMaps();
      stopClock();
    };
  });

  /** Shows the character that has just logged in, once it is listed. */
  function pickArriving() {
    if (arriving === null || !list.some((c) => c.character_id === arriving)) return;
    picked = String(arriving);
    arriving = null;
  }

  /** Logs in whichever character is picked in the browser; whether one was. */
  async function login(): Promise<boolean> {
    lastPhase = null;
    loggingIn = true;
    try {
      arriving = (await commands.loginCharacter()).character_id;
      pickArriving();
      return true;
    } catch (e) {
      if (!(isCommandError(e) && e.kind === "Cancelled")) onError(e);
      return false;
    } finally {
      loggingIn = false;
    }
  }

  async function cancelLogin() {
    try {
      await commands.cancelLogin();
    } catch (e) {
      onError(e);
    }
  }

  async function setSwitch(id: CharacterId, mapId: string, on: boolean, gated = false) {
    setPending(id, mapId, gated && on ? { kind: "checking" } : null);
    try {
      const outcome = await commands.setCharacterSwitch(id, mapId, on);
      setPending(id, mapId, switchNote(outcome));
      const question = switchQuestion(outcome);
      if (question) await ask(id, mapId, question);
    } catch (e) {
      setPending(id, mapId, null);
      onError(e);
    }
  }

  /** Puts Rust's question in the switch's place, until it is answered. */
  async function ask(id: CharacterId, mapId: string, question: SwitchQuestion) {
    const k = key(id, mapId);
    questions = { ...questions, [k]: question };
    await tick();
    // A menu closed meanwhile has no row to ask on: the switch stays as it was.
    if (details) waiting = { ...waiting, [id]: k };
  }

  $effect(() => {
    // Closing the menu cancels the questions in it.
    if (!details) {
      waiting = {};
      return;
    }
    const k = waiting[picked];
    if (k === undefined) return;
    const { [picked]: _, ...others } = waiting;
    waiting = others;
    untrack(() => askers[k]?.open());
  });

  /** The verb of a switch row's question. */
  function confirmQuestion(id: CharacterId, mapId: string, kind: SwitchQuestion["kind"]) {
    switch (kind) {
      case "share":
        return commands.confirmSharedCharacters();
      case "login":
        // The login waits in the browser with its own working Cancel
        // (rule 20's exception), so the question closes as it starts.
        void loginThenSwitch(id, mapId);
        return Promise.resolve();
      case "lastOff":
        return commands.switchOffLastCharacter(id, mapId);
    }
  }

  /** After a switch row's question was answered. */
  function questionAnswered(
    id: CharacterId,
    mapId: string,
    kind: SwitchQuestion["kind"],
    gated: boolean,
  ) {
    // Shared characters confirmed: switch on, as asked in the first place.
    if (kind === "share") void setSwitch(id, mapId, true, gated);
  }

  /**
   * Logs a character in again, then switches it on. If another one was
   * picked in the browser, Rust asks for the login again.
   */
  async function loginThenSwitch(id: CharacterId, mapId: string) {
    setPending(id, mapId, { kind: "browser" });
    const loggedIn = await login();
    // Cancel may come once the login is done, too late to stop it.
    if (pending[key(id, mapId)]?.kind !== "browser") return;
    if (loggedIn) {
      // Where the question is, should Rust ask for the login again.
      arriving = id;
      pickArriving();
      await setSwitch(id, mapId, true, true);
    } else {
      setPending(id, mapId, null);
    }
  }

  /**
   * Logs in again a character already switched on for a gated map. It stays
   * switched on, so nothing else is asked.
   */
  async function renewLogin(id: CharacterId) {
    renewing = [...renewing, id];
    await login();
    renewing = renewing.filter((r) => r !== id);
  }

  /** The switch rows whose "Others see…" controls are open, by `character:map`. */
  let shownOpen = $state.raw<string[]>([]);
  function toggleShown(k: string) {
    shownOpen = shownOpen.includes(k) ? shownOpen.filter((o) => o !== k) : [...shownOpen, k];
  }

  /** Sets what a map's other members see of a character (#401). */
  function setShown(id: CharacterId, mapId: string, shown: PresenceShown) {
    return commands.setPresenceShown(id, mapId, shown);
  }

  const SHIP_OPTIONS: { value: ShipShown; label: string }[] = [
    { value: "WithName", label: "with its name" },
    { value: "WithoutName", label: "without its name" },
    { value: "Hidden", label: "hidden" },
  ];

  async function cancelLoginThenSwitch(id: CharacterId, mapId: string) {
    setPending(id, mapId, null);
    await cancelLogin();
  }

  const loginButton = () => loginBox?.querySelector("button");
  // Cancel goes when a login ends, however it does.
  keepFocusAfter(() => phase, () => loginBox, loginButton);
  // "Log in again" and a login's Cancel come and go by themselves in a
  // character's details: focus stays in the part they are in.
  keepFocusAfter(
    () => [renewing, pending, list],
    () => details,
    (left) => {
      const part = document.getElementById(left.getAttribute("data-part") ?? "");
      return part?.querySelector<HTMLElement>("button, input") ?? loginButton();
    },
  );
</script>

{#snippet loginNew()}
  <div class="login" bind:this={loginBox}>
    <!-- aria-disabled, not disabled, while one runs: it keeps focus. -->
    <button aria-disabled={phase !== null} onclick={() => phase === null && login()}>
      {loginLabels.button}
    </button>
    {#if phase !== null}
      <button onclick={cancelLogin}>Cancel</button>
    {/if}
    {#if loginLabels.hint}
      <p class="muted" role="status">{loginLabels.hint}</p>
    {/if}
  </div>
{/snippet}

{#snippet state(character: CharacterEntry)}
  {@const id = character.character_id}
  {@const { level } = characterHealth(character, clock.now)}
  {@const { kind } = character.status}
  {@const source = character.jump_source && jumpSourceText(character.jump_source)}
  {@const loginNeeded = gatingLoginText(character)}
  <div class="state">
    <p
      class="status"
      class:trouble={level === "failed"}
      class:mild={level === "trouble" && kind === "EsiError"}
    >
      {statusText(character.status, clock.now)}
    </p>
    {#if source}
      <p class="muted">{source.text}</p>
      {#if source.reason}
        <p class="muted">{source.reason}</p>
      {/if}
    {/if}
    {#if renewing.includes(id)}
      <div class="row-note" id="login-{id}">
        <p class="muted" role="status">{loginLabels.hint}</p>
        <button data-part="login-{id}" onclick={cancelLogin}>Cancel</button>
      </div>
    {:else if loginNeeded || kind === "TokenExpired"}
      <div class="row-note" id="login-{id}">
        {#if loginNeeded}<p class="mild" role="alert">{loginNeeded}</p>{/if}
        <button data-part="login-{id}" onclick={() => renewLogin(id)}>Log in again</button>
      </div>
    {/if}
  </div>
{/snippet}

{#snippet mapSwitch(character: CharacterEntry, row: SwitchRow)}
  {@const id = character.character_id}
  {@const k = key(id, row.mapId)}
  {@const state = pending[k]}
  {@const question = questions[k]}
  {@const working = state?.kind === "checking" || state?.kind === "browser"}
  <div class="map" id="map-{k}">
    <FollowUpQuestion
      bind:this={askers[k]}
      message={question?.message ?? ""}
      detail={question?.detail}
      verb={question?.verb ?? ""}
      busyVerb={question?.busyVerb}
      danger={question?.danger ?? false}
      onConfirm={() => confirmQuestion(id, row.mapId, question.kind)}
      onAnswered={() => questionAnswered(id, row.mapId, question.kind, row.gated)}
    >
      {#snippet control()}
        <label class="switch" title="Map this character's jumps into {row.name}">
          <!-- aria-disabled, not disabled, while it works: focus
               comes back to it after its question. -->
          <input
            type="checkbox"
            checked={row.on}
            aria-disabled={working}
            onchange={(e) => {
              const on = e.currentTarget.checked;
              // The checkbox shows the topic: it changes when a push
              // says the switch did, not before (it may need asking).
              e.currentTarget.checked = row.on;
              if (!working) setSwitch(id, row.mapId, on, row.gated);
            }}
          />
          {#if row.gated}<span title="Gated map">🔒</span>{/if}
          {row.name}
          {#if row.gated && row.check !== null}
            <span class="check" class:trouble={row.check !== "Passes"} title={verdictTitle(row.check)}
              >{checkMark(row.check)}</span
            >
          {/if}
        </label>
      {/snippet}
    </FollowUpQuestion>
    {#if row.on}
      {@const open = shownOpen.includes(k)}
      <div class="shown">
        <button
          class="summary"
          aria-expanded={open}
          aria-controls="shown-{k}"
          onclick={() => toggleShown(k)}>{othersSeeText(row.shown)}</button
        >
        <div id="shown-{k}" hidden={!open}>
          <label>
            <input
              type="checkbox"
              checked={row.shown.location}
              onchange={(e) =>
                switchAtOnce(
                  e.currentTarget,
                  () => row.shown.location,
                  () => setShown(id, row.mapId, { ...row.shown, location: e.currentTarget.checked }),
                  onError,
                )}
            />
            Location
          </label>
          <label>
            Ship
            <select
              value={row.shown.ship}
              onchange={(e) =>
                changeAtOnce(
                  e.currentTarget,
                  () => row.shown.ship,
                  () =>
                    setShown(id, row.mapId, {
                      ...row.shown,
                      ship: e.currentTarget.value as ShipShown,
                    }),
                  onError,
                )}
            >
              {#each SHIP_OPTIONS as option (option.value)}
                <option value={option.value}>{option.label}</option>
              {/each}
            </select>
          </label>
          {#if !row.shown.location}
            <p class="muted">Its jumps still show on the map.</p>
          {/if}
        </div>
      </div>
    {/if}
    {#if state?.kind === "checking"}
      <p class="muted" role="status">{checkingText(character.name)}</p>
    {:else if state?.kind === "browser"}
      <div class="row-note">
        <p class="muted" role="status">{loginLabels.hint}</p>
        <button data-part="map-{k}" onclick={() => cancelLoginThenSwitch(id, row.mapId)}>Cancel</button>
      </div>
    {:else if state?.kind === "failure"}
      <p class="trouble" role="alert">{state.text}</p>
    {/if}
  </div>
{/snippet}

<DisclosureMenu>
  {#snippet toggle(attrs)}
    <CharactersButton {health} {attrs} />
  {/snippet}
  {#snippet children()}
    <GroupedPanel
      label="Characters"
      name="characters-panel"
      {groups}
      {picked}
      onPick={(id) => (picked = id)}
      listsOne={false}
      warnings={unused.map(mapWithoutCharacterText)}
      below={loginNew}
    >
      {#if list.length === 0}
        <p class="muted">Log in your EVE characters so their jumps can be mapped.</p>
      {/if}
      <!-- Hidden, not gone, while another character shows: a question, a
           refusal or a login in it is there on the way back. -->
      <div bind:this={details}>
        {#each list as character (character.character_id)}
          {@const rows = switchRows(character.switches, mapList)}
          {@const leave = logoutQuestion(character.name)}
          <div class="character" hidden={String(character.character_id) !== picked}>
            {@render state(character)}
            {#if rows.length > 0}
              <section aria-label="Maps">
                <h4>Map its jumps into</h4>
                {#each rows as row (row.mapId)}
                  {@render mapSwitch(character, row)}
                {/each}
              </section>
            {/if}
            <section aria-label="Log out">
              <FollowUpQuestion
                message={leave.message}
                detail={leave.detail}
                verb="Log out"
                busyVerb="Logging out…"
                danger
                onConfirm={() => commands.logoutCharacter(character.character_id)}
              >
                {#snippet control(ask)}
                  <button class="danger logout" onclick={ask}>Log out…</button>
                {/snippet}
              </FollowUpQuestion>
            </section>
          </div>
        {/each}
      </div>
    </GroupedPanel>
  {/snippet}
</DisclosureMenu>

<style>
  .character:not([hidden]),
  section {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: 0.5rem;
  }

  .character:not([hidden]) {
    gap: 0.75rem;
  }

  section {
    padding-top: 0.75rem;
    border-top: 1px solid var(--border);
  }

  .state,
  .map {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: 0.2rem;
  }

  h4,
  p {
    margin: 0;
    font-size: 0.9rem;
  }

  h4 {
    color: var(--muted);
    font-weight: 500;
  }

  .logout {
    justify-self: start;
  }

  .switch {
    display: flex;
    align-items: center;
    gap: 0.4rem;
    font-size: 0.9rem;
  }

  /* What the map's other members see, under a switch that is on. */
  .shown {
    margin-left: 1.4rem;
    font-size: 0.85rem;
  }

  .shown .summary {
    padding: 0;
    border: none;
    background: none;
    color: var(--muted);
    font: inherit;
    text-align: left;
    cursor: pointer;
  }

  .shown label {
    display: flex;
    align-items: center;
    gap: 0.4rem;
    margin-top: 0.25rem;
  }

  .row-note {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 0.5rem;
  }

  .check {
    font-weight: 700;
  }

  .login {
    display: flex;
    flex-wrap: wrap;
    gap: 0.5rem;
  }

  /* On a line of its own if the two don't fit one. */
  .login button:first-child {
    flex: 1 1 auto;
  }

  .login p {
    flex-basis: 100%;
  }

  .muted {
    color: var(--muted);
  }

  .trouble {
    color: var(--danger);
  }

  .mild {
    color: var(--eol-4h);
  }
</style>
