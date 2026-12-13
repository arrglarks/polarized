<script lang="ts">
  // PROTOTYPE (#181) C: everything about a gated map's gate in one drawer:
  // how you stand, the policy, your characters, members, and what happened.
  import CharCheck from "../CharCheck.svelte";
  import PolicyList from "../PolicyList.svelte";
  import {
    activeMap,
    affiliationText,
    agoText,
    checkLocally,
    gateLogin,
    gateText,
    graceLeftText,
    isOn,
    map,
    onChars,
    ownGate,
    proto,
    refusalText,
    setSwitch,
    type Character,
  } from "../state.svelte";

  const m = $derived(activeMap());
  const peers = $derived(proto.peers[m.id] ?? []);
  const log = $derived(proto.log[m.id] ?? []);
  let busy = $state<Record<number, string>>({});

  async function on(c: Character) {
    busy[c.id] = "Checking…";
    const g = await checkLocally(c.id, m.policy!);
    if (g.kind !== "passes" && g.kind !== "grace") {
      busy[c.id] = g.kind === "notAllowed" ? "Not in an allowed corp or alliance." : "Can't check now: EVE servers unreachable.";
      return;
    }
    if (!c.gateLogin) {
      busy[c.id] = "Finish the gate login in your browser…";
      await gateLogin(c.id);
    }
    delete busy[c.id];
    setSwitch(c.id, m.id, true);
  }

  function off(c: Character) {
    if (onChars(m.id).length === 1 && busy[c.id] !== "confirm") {
      busy[c.id] = "confirm";
      return;
    }
    delete busy[c.id];
    setSwitch(c.id, m.id, false);
    if (onChars(m.id).length === 0) {
      map(m.id).dropped = true;
      proto.rev++;
    }
  }
</script>

{#if proto.hub && m.policy}
  <aside class="hub" aria-label="Access to {m.name}">
    <header>
      <h2>🔒 Access to {m.name}</h2>
      <button onclick={() => (proto.hub = false)} aria-label="Close">×</button>
    </header>

    <section class="status">
      {#if m.dropped}
        <p class="bad"><b>Disconnected.</b> None of your characters here is in an allowed corp or alliance. You keep your copy, but get no new updates. Switch one on below.</p>
      {:else if m.refusal}
        <p class="bad"><b>Refused.</b> {refusalText(m.refusal, m.name).long}</p>
      {:else if onChars(m.id).length === 0}
        <p class="warn"><b>Choose who you'll be.</b> Switch on at least one character below; {m.name} can't sync until you do.</p>
      {:else if proto.esiDown !== null}
        {@const oldest = Math.min(...onChars(m.id).map((c) => c.checkedAt ?? Date.now()))}
        <p class="warn"><b>EVE servers unreachable.</b> You're in on your last check ({agoText(oldest)}) for another {graceLeftText(oldest)}. Members never checked can't join until they're back.</p>
      {:else}
        <p class="good"><b>You're in.</b> Members see you as {onChars(m.id).map((c) => c.name).join(", ")}.</p>
      {/if}
    </section>

    <section>
      <h3>Who can join</h3>
      <PolicyList policy={m.policy} />
      <p class="muted">Fixed for this map. A different list means moving to a new map.</p>
    </section>

    <section>
      <h3>Your characters</h3>
      <p class="muted">Each one you switch on is shown to every member and checked through its own gate login.</p>
      <ul class="rows">
        {#each proto.chars as c (c.id)}
          {@const g = ownGate(c, m.policy)}
          {@const isOnHere = isOn(c.id, m.id)}
          <li>
            <span class="who"><b>{c.name}</b> <CharCheck {c} policy={m.policy} /></span>
            <span class="gl">{c.gateLogin ? "gate login ✓" : "no gate login yet"}</span>
            {#if busy[c.id] === "confirm"}
              <span class="confirm">
                Your last character: switching it off disconnects you.
                <button onclick={() => delete busy[c.id]}>Cancel</button>
                <button class="danger" onclick={() => off(c)}>Switch off</button>
              </span>
            {:else if busy[c.id]}
              <span class="muted">{busy[c.id]}</span>
            {:else if isOnHere}
              <button onclick={() => off(c)}>Switch off</button>
            {:else}
              <button class="primary" disabled={g.kind === "notAllowed"} onclick={() => on(c)}>Switch on</button>
            {/if}
          </li>
        {/each}
      </ul>
    </section>

    <section>
      <h3>Members</h3>
      {#if peers.length === 0}
        <p class="muted">No other members yet.</p>
      {/if}
      <ul class="members">
        {#each peers as p (p.address)}
          <li data-state={p.state}>
            <span class="addr">{p.address}</span>
            <span class="st">{p.state === "dropped" ? `dropped ${agoText(p.since)} · tried again in 60 min` : p.state === "unreachable" ? `unreachable since ${agoText(p.since)}` : "connected"}</span>
            {#each p.chars as c (c.id)}
              <span class="pc" data-gate={c.gate.kind}>{c.name} · {affiliationText(c.corp)} · {gateText(c.gate)}</span>
            {/each}
          </li>
        {/each}
      </ul>
    </section>

    <section>
      <h3>What happened</h3>
      <ul class="log">
        {#each log as e, i (i)}
          <li data-level={e.level}><span class="t">{agoText(e.at)}</span> {e.text}</li>
        {/each}
      </ul>
    </section>
  </aside>
{/if}

<style>
  .hub {
    position: absolute;
    top: 0;
    right: 0;
    bottom: 0;
    z-index: 6;
    width: min(28rem, 100%);
    overflow: auto;
    padding: 0.75rem 1rem 7rem;
    border-left: 1px solid var(--border);
    background: var(--surface);
    box-shadow: -4px 0 16px rgb(0 0 0 / 0.1);
  }
  header {
    display: flex;
    justify-content: space-between;
    align-items: center;
  }
  h2 {
    margin: 0;
    font-size: 1.1rem;
  }
  h3 {
    margin: 1rem 0 0.3rem;
    font-size: 0.8rem;
    text-transform: uppercase;
    color: var(--muted);
  }
  header button {
    border: none;
    background: none;
    font-size: 1.2rem;
  }
  p {
    margin: 0.3rem 0 0;
  }
  .status p {
    padding: 0.5rem 0.65rem;
    border-left: 4px solid var(--accent);
    background: color-mix(in srgb, var(--accent) 8%, transparent);
  }
  .status .warn {
    border-color: var(--eol-4h);
    background: color-mix(in srgb, var(--eol-4h) 10%, transparent);
  }
  .status .bad {
    border-color: var(--danger);
    background: color-mix(in srgb, var(--danger) 10%, transparent);
  }
  .muted {
    color: var(--muted);
    font-size: 0.85rem;
  }
  ul {
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .rows {
    display: grid;
    gap: 0.6rem;
    margin-top: 0.4rem;
  }
  .rows li {
    display: grid;
    grid-template-columns: 1fr auto;
    gap: 0.1rem 0.5rem;
    align-items: center;
  }
  .who {
    display: grid;
  }
  .gl {
    grid-column: 1;
    font-size: 0.8rem;
    color: var(--muted);
  }
  .rows li > button,
  .rows li > .muted {
    grid-column: 2;
    grid-row: 1 / span 2;
  }
  .confirm {
    grid-column: 1 / span 2;
    font-size: 0.85rem;
    color: var(--danger);
  }
  .members {
    display: grid;
    gap: 0.5rem;
  }
  .members li {
    display: grid;
    font-size: 0.85rem;
  }
  .addr {
    font-family: ui-monospace, monospace;
    font-weight: 600;
  }
  .st {
    color: var(--muted);
  }
  [data-state="dropped"] .st {
    color: var(--danger);
  }
  .pc {
    margin-left: 0.75rem;
  }
  .pc[data-gate="notAllowed"] {
    color: var(--danger);
    text-decoration: line-through;
  }
  .pc[data-gate="grace"] {
    color: var(--eol-4h);
  }
  .log li {
    font-size: 0.85rem;
    padding: 0.15rem 0;
  }
  .log .t {
    color: var(--muted);
    margin-right: 0.3rem;
  }
  .log [data-level="warn"] {
    color: var(--eol-4h);
  }
  .log [data-level="bad"] {
    color: var(--danger);
  }
  .danger {
    border-color: var(--danger);
    color: var(--danger);
  }
</style>
