<script lang="ts">
  // PROTOTYPE (#181) B: switching a character on for a gated map, as a
  // guided dialog: the local check, the gate login, then a last word.
  import Dialog from "../Dialog.svelte";
  import PolicyList from "../PolicyList.svelte";
  import {
    affiliationText,
    char,
    checkLocally,
    gateLogin,
    map,
    proto,
    setSwitch,
    type Gate,
  } from "../state.svelte";

  const flow = proto.gateFlow!;
  const c = char(flow.charId);
  const m = map(flow.mapId);

  let gate = $state<Gate | null>(null);
  let browser = $state(false);

  $effect(() => {
    checkLocally(c.id, m.policy!).then((g) => (gate = g));
  });

  const ok = $derived(gate?.kind === "passes" || gate?.kind === "grace");

  function close() {
    proto.gateFlow = null;
  }

  async function login() {
    browser = true;
    await gateLogin(c.id);
    browser = false;
  }
</script>

<Dialog title="Switch {c.name} on for {m.name}" onClose={close}>
  <ol class="flow">
    <li class:done={gate !== null} class:bad={gate !== null && !ok}>
      <b>In an allowed corp or alliance?</b>
      {#if gate === null}
        <span class="muted">Checking {affiliationText(c.corp)}…</span>
      {:else if ok}
        <span class="good">Yes: {affiliationText(c.corp)}</span>
      {:else if gate.kind === "notAllowed"}
        <span class="badtext">No. {c.name} is in {affiliationText(c.corp)}, and {m.name} only lets in:</span>
        <PolicyList policy={m.policy!} />
      {:else}
        <span class="badtext">Can't tell: the EVE servers are unreachable, and {c.name} hasn't been checked before. Try again later.</span>
      {/if}
    </li>
    <li class:done={c.gateLogin} class:dim={!ok}>
      <b>Gate login</b>
      {#if c.gateLogin}
        <span class="good">Done</span>
      {:else}
        <span class="muted">
          Members check {c.name} themselves with a second EVE login that proves who it is. It grants no
          access to your character.
        </span>
        <button class="primary" disabled={!ok || browser} onclick={login}>
          {browser ? "Finish in your browser…" : "Log in for gating"}
        </button>
      {/if}
    </li>
    <li class:dim={!ok || !c.gateLogin}>
      <b>Shown to members</b>
      <span class="muted">Every member of {m.name} will see {c.name}, where it is and its jumps.</span>
    </li>
  </ol>
  <div class="actions">
    <button onclick={close}>Cancel</button>
    <button
      class="primary"
      disabled={!ok || !c.gateLogin}
      onclick={() => {
        setSwitch(c.id, m.id, true);
        close();
      }}>Switch on</button
    >
  </div>
</Dialog>

<style>
  .flow {
    display: grid;
    gap: 0.75rem;
    margin: 0;
    padding-left: 1.25rem;
  }
  .flow li {
    display: grid;
    gap: 0.25rem;
    justify-items: start;
  }
  .dim {
    opacity: 0.45;
  }
  .good {
    color: var(--accent);
  }
  .badtext,
  .bad b {
    color: var(--danger);
  }
  .muted {
    color: var(--muted);
    font-size: 0.9rem;
  }
</style>
