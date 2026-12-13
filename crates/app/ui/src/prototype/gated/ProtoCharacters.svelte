<script lang="ts">
  // PROTOTYPE (#181): the Characters menu, with gated maps. How a switch-on
  // in a gated map runs depends on the variant:
  //   A: inline in the row (check, then the gate login button right there)
  //   B: opens the guided switch-on dialog
  //   C: gated maps are managed in the map's access hub
  import CharCheck from "./CharCheck.svelte";
  import {
    checkLocally,
    gateLogin,
    isOn,
    onChars,
    ownGate,
    proto,
    setSwitch,
    char,
    map,
    affiliationText,
    type Character,
    type ProtoMap,
  } from "./state.svelte";

  let open = $state(false);
  /** A: the row in progress, keyed `${charId}:${mapId}`. */
  let pending = $state<Record<string, "checking" | "needsLogin" | "browser" | "confirmOff" | string>>({});

  const trouble = $derived(
    proto.maps.some((m) => m.policy && (m.dropped || onChars(m.id).length === 0)),
  );

  async function switchOn(c: Character, m: ProtoMap) {
    const key = `${c.id}:${m.id}`;
    if (!m.policy) return setSwitch(c.id, m.id, true);
    if (proto.variant === "B") {
      proto.gateFlow = { charId: c.id, mapId: m.id };
      open = false;
      return;
    }
    pending[key] = "checking";
    const g = await checkLocally(c.id, m.policy);
    if (g.kind === "notAllowed") {
      pending[key] = `${c.name} isn't in an allowed corp or alliance of ${m.name}.`;
      return;
    }
    if (g.kind === "unverifiable") {
      pending[key] = `Can't check ${c.name}: the EVE servers are unreachable. Try again later.`;
      return;
    }
    if (!c.gateLogin) {
      pending[key] = "needsLogin";
      return;
    }
    delete pending[key];
    setSwitch(c.id, m.id, true);
  }

  async function doGateLogin(c: Character, m: ProtoMap) {
    const key = `${c.id}:${m.id}`;
    pending[key] = "browser";
    await gateLogin(c.id);
    delete pending[key];
    setSwitch(c.id, m.id, true);
  }

  function switchOff(c: Character, m: ProtoMap) {
    const key = `${c.id}:${m.id}`;
    if (m.policy && onChars(m.id).length === 1 && pending[key] !== "confirmOff") {
      pending[key] = "confirmOff";
      return;
    }
    delete pending[key];
    setSwitch(c.id, m.id, false);
    if (m.policy && onChars(m.id).length === 0) {
      map(m.id).dropped = true;
      proto.rev++;
    }
  }

  function openHub(m: ProtoMap) {
    proto.active = m.id;
    proto.hub = true;
    proto.rev++;
    open = false;
  }
</script>

<div class="menu">
  <button onclick={() => (open = !open)} aria-expanded={open} class:trouble>
    Characters ({proto.chars.length}){#if trouble}<span class="badge">!</span>{/if}
  </button>
  {#if open}
    <div class="panel">
      <ul>
        {#each proto.chars as c (c.id)}
          <li>
            <div class="head">
              <span class="name">{c.name}</span>
              <button>Log out</button>
            </div>
            <span class="status">
              Logged in · {affiliationText(c.corp)}
              {#if c.gateLogin}<span class="gl" title="A separate login that proves this character to members of gated maps. It grants no access to your character.">· gate login ✓</span>{/if}
            </span>
            {#each proto.maps as m (m.id)}
              {@const key = `${c.id}:${m.id}`}
              {@const p = pending[key]}
              {#if m.policy && proto.variant === "C"}
                <div class="switch">
                  <span class="lock" title="Gated map">🔒</span>
                  <span>{m.name}</span>
                  <span class="state">{isOn(c.id, m.id) ? "on" : "off"}</span>
                  <button class="link" onclick={() => openHub(m)}>Access ›</button>
                </div>
              {:else}
                <label class="switch">
                  <input
                    type="checkbox"
                    checked={isOn(c.id, m.id)}
                    disabled={p === "checking" || p === "browser"}
                    onchange={(e) => {
                      const on = e.currentTarget.checked;
                      e.currentTarget.checked = isOn(c.id, m.id);
                      on ? switchOn(c, m) : switchOff(c, m);
                    }}
                  />
                  {#if m.policy}<span class="lock" title="Gated map">🔒</span>{/if}
                  {m.name}
                  {#if m.policy && proto.variant === "A" && !p}
                    <span class="mini"><CharCheck {c} policy={m.policy} /></span>
                  {/if}
                </label>
                {#if p === "checking"}
                  <p class="row-note">Checking {c.name}'s corp and alliance…</p>
                {:else if p === "needsLogin"}
                  <div class="row-note ask">
                    <span>
                      {c.name} passes. Members of {m.name} check it themselves, so it needs a
                      <b>gate login</b>: a second EVE login that proves who it is and grants no access.
                    </span>
                    <div class="btns">
                      <button onclick={() => delete pending[key]}>Cancel</button>
                      <button class="primary" onclick={() => doGateLogin(c, m)}>Log in for gating</button>
                    </div>
                  </div>
                {:else if p === "browser"}
                  <p class="row-note">Finish the gate login in your browser…</p>
                {:else if p === "confirmOff"}
                  <div class="row-note ask">
                    <span>{c.name} is your last character on {m.name}. Switching it off disconnects you: you keep your copy, but get no new updates.</span>
                    <div class="btns">
                      <button onclick={() => delete pending[key]}>Cancel</button>
                      <button class="danger" onclick={() => switchOff(c, m)}>Switch off</button>
                    </div>
                  </div>
                {:else if p}
                  <p class="row-note error">{p}</p>
                {/if}
              {/if}
            {/each}
          </li>
        {/each}
      </ul>
      {#each proto.maps.filter((m) => m.policy && onChars(m.id).length === 0) as m (m.id)}
        <p class="trouble-line">
          {m.name} is gated and none of your characters is switched on for it, so it can't sync.
        </p>
      {/each}
      <div class="login"><button class="primary">Log in a character</button></div>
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
    width: min(28rem, calc(100vw - 2rem));
    max-height: calc(100vh - 12rem);
    overflow: auto;
    padding: 0.75rem;
    border: 1px solid var(--border);
    border-radius: 6px;
    background: var(--surface);
  }
  ul {
    display: grid;
    gap: 0.75rem;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .head {
    display: flex;
    justify-content: space-between;
  }
  .name {
    font-weight: 600;
  }
  .status {
    display: block;
    color: var(--muted);
    font-size: 0.85rem;
  }
  .gl {
    color: var(--accent);
  }
  .switch {
    display: flex;
    align-items: center;
    gap: 0.4rem;
    font-size: 0.9rem;
    margin-top: 0.15rem;
  }
  .switch .state {
    color: var(--muted);
  }
  .mini {
    margin-left: auto;
    font-size: 0.8rem;
  }
  .lock {
    font-size: 0.8rem;
  }
  .link {
    margin-left: auto;
    border: none;
    background: none;
    color: var(--accent);
  }
  .row-note {
    margin: 0.2rem 0 0.2rem 1.5rem;
    font-size: 0.85rem;
    color: var(--muted);
  }
  .ask {
    display: grid;
    gap: 0.4rem;
    padding: 0.5rem;
    border: 1px solid var(--accent);
    border-radius: 4px;
    color: var(--text);
  }
  .btns {
    display: flex;
    justify-content: flex-end;
    gap: 0.4rem;
  }
  .error,
  .trouble-line {
    color: var(--danger);
    margin: 0;
  }
  .row-note.error {
    margin-left: 1.5rem;
  }
  .trouble {
    border-color: var(--danger);
  }
  .badge {
    margin-left: 0.35rem;
    font-weight: 700;
    color: var(--danger);
  }
  button.danger {
    border-color: var(--danger);
    color: var(--danger);
  }
  .login {
    display: flex;
  }
  .login button {
    flex: 1;
  }
</style>
