<script lang="ts">
  import { onMount, tick } from "svelte";
  import {
    commands,
    events,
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
    GATE_LOGIN_WAITING,
    checkMark,
    checkingText,
    gateLoginExpiredText,
    gateLoginText,
    gatedWithoutCharacterText,
    loginText,
    logoutQuestion,
    menuNeedsAttention,
    needsAttention,
    othersSeeText,
    statusText,
    switchNote,
    switchQuestion,
    switchRows,
    type SwitchNote,
    type SwitchQuestion,
  } from "./characters";
  import DisclosureMenu from "./DisclosureMenu.svelte";
  import { isCommandError } from "./errors";
  import { jumpSourceText } from "./eveLogs";
  import { FocusFallback } from "./focusFallback";
  import FollowUpQuestion from "./FollowUpQuestion.svelte";
  import MenuPanel from "./MenuPanel.svelte";
  import { subscribe } from "./topic";
  import { verdictTitle } from "./verdict";

  let { onError }: { onError: (e: unknown) => void } = $props();

  let characters = $state.raw<Characters | null>(null);
  let maps = $state.raw<Maps | null>(null);
  let loggingIn = $state(false);
  let loginButton = $state<HTMLButtonElement>();

  /** Each switch row's question, by `character:map`: what Rust last asked. */
  let questions = $state.raw<Record<string, SwitchQuestion>>({});
  /** Each switch row's follow-up question, to open it once Rust asks. */
  const askers: Record<string, { open(): void } | null> = {};
  /** Each character's row, by id, for focus after a log out. */
  const rows: Record<CharacterId, HTMLLIElement | null> = {};
  /** Focus after a log out: the next row, or else "Log in a character". */
  const afterLogout = new FocusFallback();

  /**
   * A gated switch row's state while it is worked on, by `character:map`:
   * being checked, its gate login open in the browser, or what Rust said.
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
  const gatedWithoutCharacter = $derived(characters?.gated_maps_without_character ?? []);
  const trouble = $derived(menuNeedsAttention(list, gatedWithoutCharacter));
  /** Characters whose gate login, asked for from their row, is in the browser. */
  let renewing = $state.raw<CharacterId[]>([]);
  const mapName = (mapId: string) => maps?.maps.find((m) => m.map_id === mapId)?.name ?? "";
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
        characters = v;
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

  async function login() {
    lastPhase = null;
    loggingIn = true;
    try {
      await commands.loginCharacter();
    } catch (e) {
      if (!(isCommandError(e) && e.kind === "Cancelled")) onError(e);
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
    askers[k]?.open();
  }

  /** The verb of a switch row's question. */
  function confirmQuestion(id: CharacterId, mapId: string, kind: SwitchQuestion["kind"]) {
    switch (kind) {
      case "share":
        return commands.confirmSharedCharacters();
      case "gateLogin":
        // The login waits in the browser with its own working Cancel
        // (rule 20's exception), so the question closes as it starts.
        void gateLogin(id, mapId);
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

  async function gateLogin(id: CharacterId, mapId: string) {
    setPending(id, mapId, { kind: "browser" });
    try {
      await commands.gateLoginCharacter(id);
    } catch (e) {
      setPending(id, mapId, null);
      if (!(isCommandError(e) && e.kind === "Cancelled")) onError(e);
      return;
    }
    await setSwitch(id, mapId, true, true);
  }

  /**
   * Logs in again the gate login of a character already switched on for a
   * gated map. It stays switched on, so nothing else is asked.
   */
  async function renewGateLogin(id: CharacterId) {
    renewing = [...renewing, id];
    try {
      await commands.gateLoginCharacter(id);
    } catch (e) {
      if (!(isCommandError(e) && e.kind === "Cancelled")) onError(e);
    } finally {
      renewing = renewing.filter((r) => r !== id);
    }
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

  async function cancelGateLogin(id: CharacterId, mapId: string) {
    setPending(id, mapId, null);
    await cancelLogin();
  }

  /**
   * Log out's verb. Its row goes once the topic says so; if focus was in
   * it, it moves to the next row, or else to "Log in a character".
   */
  async function logout(id: CharacterId) {
    const row = rows[id];
    if (row) {
      afterLogout.leaving(row, {
        next: row.nextElementSibling as HTMLElement | null,
        container: loginButton,
      });
    }
    try {
      await commands.logoutCharacter(id);
    } catch (e) {
      afterLogout.cancel();
      throw e;
    }
  }

  $effect(() => {
    void list;
    afterLogout.settle();
  });
</script>

<DisclosureMenu>
  {#snippet toggle(attrs)}
    <button
      {...attrs}
      class:trouble
      title={trouble ? "A character needs attention" : "Characters"}
    >
      Characters ({list.length}){#if trouble}<span class="badge" role="img" aria-label="needs attention">!</span>{/if}
    </button>
  {/snippet}
  {#snippet children()}
    <MenuPanel label="Characters" name="characters-panel">
      {#each gatedWithoutCharacter as mapId (mapId)}
        <p class="trouble">{gatedWithoutCharacterText(mapName(mapId))}</p>
      {/each}
      {#if list.length === 0}
        <p class="muted">
          Log in your EVE characters so their jumps can be mapped.
        </p>
      {:else}
        <ul>
          {#each list as character (character.character_id)}
            {@const expired = gateLoginExpiredText(character)}
            {@const leave = logoutQuestion(character.name)}
            {@const source = character.jump_source && jumpSourceText(character.jump_source)}
            <li bind:this={rows[character.character_id]} tabindex="-1">
              <span class="name">{character.name}</span>
              <span class="status" class:trouble={needsAttention(character.status)}>
                {statusText(character.status, clock.now)}{#if gateLoginText(character.gate_login)}<span
                    title="A separate login that proves this character to members of gated maps. It grants no access to your character."
                  >{" · "}{gateLoginText(character.gate_login)}</span
                  >{/if}
              </span>
              <FollowUpQuestion
                message={leave.message}
                detail={leave.detail}
                verb="Log out"
                busyVerb="Logging out…"
                danger
                onConfirm={() => logout(character.character_id)}
              >
                {#snippet control(ask)}
                  <button class="danger logout" onclick={ask}>Log out…</button>
                {/snippet}
              </FollowUpQuestion>
              {#if source}
                <p class="row-note">{source.text}</p>
                {#if source.reason}
                  <p class="row-note muted">{source.reason}</p>
                {/if}
              {/if}
              {#if renewing.includes(character.character_id)}
                <div class="row-note">
                  <p class="muted" role="status">{GATE_LOGIN_WAITING}</p>
                  <button onclick={cancelLogin}>Cancel</button>
                </div>
              {:else if expired}
                <div class="row-note">
                  <p class="trouble" role="alert">{expired}</p>
                  <button
                    onclick={() => renewGateLogin(character.character_id)}
                    >Log in for gating</button
                  >
                </div>
              {/if}
              {#each switchRows(character.switches, maps?.maps ?? []) as row (row.mapId)}
                {@const k = key(character.character_id, row.mapId)}
                {@const state = pending[k]}
                {@const question = questions[k]}
                {@const working = state?.kind === "checking" || state?.kind === "browser"}
                <FollowUpQuestion
                  bind:this={askers[k]}
                  message={question?.message ?? ""}
                  detail={question?.detail}
                  verb={question?.verb ?? ""}
                  busyVerb={question?.busyVerb}
                  danger={question?.danger ?? false}
                  onConfirm={() => confirmQuestion(character.character_id, row.mapId, question.kind)}
                  onAnswered={() =>
                    questionAnswered(character.character_id, row.mapId, question.kind, row.gated)}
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
                          if (!working) setSwitch(character.character_id, row.mapId, on, row.gated);
                        }}
                      />
                      {#if row.gated}<span title="Gated map">🔒</span>{/if}
                      {row.name}
                      {#if row.gated && row.check !== null}
                        <span
                          class="check"
                          class:trouble={row.check !== "Passes"}
                          title={verdictTitle(row.check)}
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
                              () =>
                                setShown(character.character_id, row.mapId, {
                                  ...row.shown,
                                  location: e.currentTarget.checked,
                                }),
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
                                setShown(character.character_id, row.mapId, {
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
                  <p class="row-note muted" role="status">{checkingText(character.name)}</p>
                {:else if state?.kind === "browser"}
                  <div class="row-note">
                    <p class="muted" role="status">{GATE_LOGIN_WAITING}</p>
                    <button onclick={() => cancelGateLogin(character.character_id, row.mapId)}
                      >Cancel</button
                    >
                  </div>
                {:else if state?.kind === "failure"}
                  <p class="row-note trouble" role="alert">{state.text}</p>
                {/if}
              {/each}
            </li>
          {/each}
        </ul>
      {/if}
      <div class="login">
        <button bind:this={loginButton} onclick={login} disabled={phase !== null}>
          {loginLabels.button}
        </button>
        {#if phase !== null}
          <button onclick={cancelLogin}>Cancel</button>
        {/if}
      </div>
      {#if loginLabels.hint}
        <p class="muted" role="status">{loginLabels.hint}</p>
      {/if}
    </MenuPanel>
  {/snippet}
</DisclosureMenu>

<style>
  ul {
    display: grid;
    gap: 0.4rem;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  li {
    display: grid;
    grid-template-columns: 1fr auto;
    align-items: center;
    column-gap: 0.5rem;
  }

  .name {
    font-weight: 600;
  }

  .status {
    grid-column: 1;
    color: var(--muted);
    font-size: 0.9rem;
  }

  .logout {
    grid-column: 2;
    grid-row: 1 / span 2;
  }

  /* A row's follow-up question takes the row's whole width, in its
     control's place. */
  li :global(.ask) {
    grid-column: 1 / -1;
  }

  .switch {
    grid-column: 1 / span 2;
    display: flex;
    align-items: center;
    gap: 0.4rem;
    font-size: 0.9rem;
  }

  .trouble {
    color: var(--danger);
  }

  /* What the map's other members see, under a switch that is on. */
  .shown {
    grid-column: 1 / span 2;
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
    grid-column: 1 / span 2;
    margin: 0;
    font-size: 0.9rem;
  }

  div.row-note {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.5rem;
  }

  .check {
    font-weight: 700;
  }

  p.trouble {
    margin: 0;
  }

  button.trouble {
    border-color: var(--danger);
  }

  .badge {
    margin-left: 0.35rem;
    font-weight: 700;
  }

  .login {
    display: flex;
    gap: 0.5rem;
  }

  .login button:first-child {
    flex: 1;
  }

  .muted {
    margin: 0;
    color: var(--muted);
  }
</style>
