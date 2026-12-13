<script lang="ts">
  import { onMount } from "svelte";
  import {
    commands,
    events,
    type CharacterId,
    type Characters,
    type LoginPhase,
    type Maps,
  } from "./bindings";
  import { clock, useClock } from "./clock.svelte";
  import {
    GATE_LOGIN_WAITING,
    checkMark,
    checkingText,
    gateLoginExpiredText,
    gateLoginText,
    gatedWithoutCharacterText,
    loginText,
    menuNeedsAttention,
    needsAttention,
    sharedCharacterQuestion,
    statusText,
    switchNote,
    switchRows,
    type SwitchNote,
  } from "./characters";
  import { isCommandError } from "./errors";
  import { subscribe } from "./topic";
  import { verdictTitle } from "./verdict";

  let { onError }: { onError: (e: unknown) => void } = $props();

  let characters = $state.raw<Characters | null>(null);
  let maps = $state.raw<Maps | null>(null);
  let open = $state(false);
  let loggingIn = $state(false);
  /** A switch-on waiting for the one-time shared-character confirmation. */
  let asking = $state.raw<{
    id: CharacterId;
    mapId: string;
    gated: boolean;
    question: string;
  } | null>(null);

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
    asking = null;
    setPending(id, mapId, gated && on ? { kind: "checking" } : null);
    try {
      const outcome = await commands.setCharacterSwitch(id, mapId, on);
      if (outcome.kind === "NeedsConfirmation") {
        asking = {
          id,
          mapId,
          gated,
          question: sharedCharacterQuestion(outcome.character, outcome.maps) };
      }
      setPending(id, mapId, switchNote(outcome));
    } catch (e) {
      setPending(id, mapId, null);
      onError(e);
    }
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

  async function cancelGateLogin(id: CharacterId, mapId: string) {
    setPending(id, mapId, null);
    await cancelLogin();
  }

  async function switchOffLast(id: CharacterId, mapId: string) {
    setPending(id, mapId, null);
    try {
      await commands.switchOffLastCharacter(id, mapId);
    } catch (e) {
      onError(e);
    }
  }

  async function confirmSharing() {
    if (asking === null) return;
    const { id, mapId, gated } = asking;
    try {
      await commands.confirmSharedCharacters();
    } catch (e) {
      asking = null;
      onError(e);
      return;
    }
    await setSwitch(id, mapId, true, gated);
  }

  async function logout(id: CharacterId) {
    try {
      await commands.logoutCharacter(id);
    } catch (e) {
      onError(e);
    }
  }
</script>

<div class="menu">
  <button
    onclick={() => (open = !open)}
    aria-expanded={open}
    class:trouble
    title={trouble ? "A character needs attention" : "Characters"}
  >
    Characters ({list.length}){#if trouble}<span class="badge" aria-label="needs attention">!</span>{/if}
  </button>
  {#if open}
    <div class="panel">
      {#if asking}
        <div class="ask" role="alertdialog" aria-label="Share a character between maps">
          <p>{asking.question}</p>
          <div class="ask-buttons">
            <button onclick={() => (asking = null)}>Cancel</button>
            <button class="primary" onclick={confirmSharing}>Switch on</button>
          </div>
        </div>
      {/if}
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
            <li>
              <span class="name">{character.name}</span>
              <span class="status" class:trouble={needsAttention(character.status)}>
                {statusText(character.status, clock.now)}{#if gateLoginText(character.gate_login)}<span
                    title="A separate login that proves this character to members of gated maps. It grants no access to your character."
                  >{" · "}{gateLoginText(character.gate_login)}</span
                  >{/if}
              </span>
              <button onclick={() => logout(character.character_id)}>Log out</button>
              {#if renewing.includes(character.character_id)}
                <div class="row-note">
                  <p class="muted" role="status">{GATE_LOGIN_WAITING}</p>
                  <button onclick={cancelLogin}>Cancel</button>
                </div>
              {:else if expired}
                <div class="row-note">
                  <p class="trouble" role="alert">{expired}</p>
                  <button
                    class="primary"
                    onclick={() => renewGateLogin(character.character_id)}
                    >Log in for gating</button
                  >
                </div>
              {/if}
              {#each switchRows(character.switches, maps?.maps ?? []) as row (row.mapId)}
                {@const state = pending[key(character.character_id, row.mapId)]}
                <label class="switch" title="Map this character's jumps into {row.name}">
                  <input
                    type="checkbox"
                    checked={row.on}
                    disabled={state?.kind === "checking" || state?.kind === "browser"}
                    onchange={(e) => {
                      const on = e.currentTarget.checked;
                      // The checkbox shows the topic: it changes when a push
                      // says the switch did, not before (it may need asking).
                      e.currentTarget.checked = row.on;
                      setSwitch(character.character_id, row.mapId, on, row.gated);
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
                {:else if state?.kind === "gateLogin"}
                  <div class="row-note ask" role="alertdialog" aria-label="Gate login">
                    <p>{state.text}</p>
                    <div class="ask-buttons">
                      <button onclick={() => setPending(character.character_id, row.mapId, null)}
                        >Cancel</button
                      >
                      <button
                        class="primary"
                        onclick={() => gateLogin(character.character_id, row.mapId)}
                        >Log in for gating</button
                      >
                    </div>
                  </div>
                {:else if state?.kind === "lastOff"}
                  <div class="row-note ask" role="alertdialog" aria-label="Switch off the last character">
                    <p>{state.text}</p>
                    <div class="ask-buttons">
                      <button onclick={() => setPending(character.character_id, row.mapId, null)}
                        >Cancel</button
                      >
                      <button
                        class="danger"
                        onclick={() => switchOffLast(character.character_id, row.mapId)}
                        >Switch off</button
                      >
                    </div>
                  </div>
                {/if}
              {/each}
            </li>
          {/each}
        </ul>
      {/if}
      <div class="login">
        <button class="primary" onclick={login} disabled={phase !== null}>
          {loginLabels.button}
        </button>
        {#if phase !== null}
          <button onclick={cancelLogin}>Cancel</button>
        {/if}
      </div>
      {#if loginLabels.hint}
        <p class="muted" role="status">{loginLabels.hint}</p>
      {/if}
    </div>
  {/if}
</div>

<style>
  .menu {
    position: relative;
  }

  .panel {
    position: absolute;
    right: 0;
    top: calc(100% + 0.25rem);
    z-index: 10;
    display: grid;
    gap: 0.5rem;
    width: min(26rem, calc(100vw - 2rem));
    padding: 0.75rem;
    border: 1px solid var(--border);
    border-radius: 6px;
    background: var(--surface);
  }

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

  li button {
    grid-column: 2;
    grid-row: 1 / span 2;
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

  .row-note {
    grid-column: 1 / span 2;
    margin: 0;
    font-size: 0.9rem;
  }

  div.row-note:not(.ask) {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.5rem;
  }

  .check {
    font-weight: 700;
  }

  .danger {
    border-color: var(--danger);
    background: var(--danger);
    color: var(--surface);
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

  .ask {
    display: grid;
    gap: 0.5rem;
    padding: 0.5rem;
    border: 1px solid var(--accent);
    border-radius: 4px;
  }

  .ask p {
    margin: 0;
  }

  .ask-buttons {
    display: flex;
    justify-content: flex-end;
    gap: 0.5rem;
  }

  .login {
    display: flex;
    gap: 0.5rem;
  }

  .login .primary {
    flex: 1;
  }

  .muted {
    margin: 0;
    color: var(--muted);
  }
</style>
