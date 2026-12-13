<script lang="ts">
  // PROTOTYPE (#181): the Peers menu. In a gated map (A and B) each peer
  // lists the gate characters it proved; in C that lives in the access hub
  // and this menu stays as it is today.
  import PolicyList from "./PolicyList.svelte";
  import {
    activeMap,
    affiliationText,
    agoText,
    gateText,
    onChars,
    proto,
    refusalText,
  } from "./state.svelte";

  let { onLeave }: { onLeave: () => void } = $props();
  let open = $state(false);

  const m = $derived(activeMap());
  const peers = $derived(proto.peers[m.id] ?? []);
  const connected = $derived(m.dropped ? 0 : peers.filter((p) => p.state === "connected").length);
  const showGate = $derived(m.policy !== null && proto.variant !== "C");
  const trouble = $derived(m.dropped || m.refusal !== null || peers.some((p) => p.state === "dropped"));
</script>

<div class="peers-menu">
  <button onclick={() => (open = !open)} aria-expanded={open} class:trouble>
    {#if showGate}🔒 {/if}Peers: {peers.length === 0 ? "no peers yet" : `${connected}/${peers.length} peers`}
  </button>
  {#if open}
    <div class="panel">
      {#if showGate && m.policy}
        <section class="gate">
          <b>Gated:</b> members must be in
          <PolicyList policy={m.policy} />
        </section>
      {/if}
      {#if m.dropped}
        <p class="bad">
          Disconnected: none of your characters on {m.name} is in an allowed corp or alliance. You keep
          your copy, but get no new updates. Switch one on in Characters.
        </p>
      {:else if m.refusal}
        <p class="bad">{refusalText(m.refusal, m.name).long}</p>
      {:else if showGate}
        <p class="muted">
          You're shown as {onChars(m.id).map((c) => c.name).join(", ") || "nobody yet"}.
        </p>
      {/if}
      {#if peers.length === 0}
        <p class="muted">Nobody else is on this map yet.</p>
      {:else}
        <ul>
          {#each peers as p (p.address)}
            <li data-state={p.state}>
              <div class="line">
                <span class="address">{p.address}</span>
                <span class="state">
                  {#if p.state === "connected"}connected{:else if p.state === "unreachable"}unreachable since {agoText(p.since)}{:else}dropped {agoText(p.since)}: no character allowed, tried again in 60 min{/if}
                </span>
              </div>
              {#if showGate}
                {#each p.chars as c (c.id)}
                  <div class="char" data-gate={c.gate.kind}>
                    <span>{c.name}</span>
                    <span class="aff">{affiliationText(c.corp)}</span>
                    <span class="g">{gateText(c.gate)}</span>
                  </div>
                {/each}
              {/if}
            </li>
          {/each}
        </ul>
      {/if}
      <div class="actions">
        <button onclick={onLeave}>Leave map…</button>
        <button class="primary">Copy invite</button>
      </div>
    </div>
  {/if}
</div>

<style>
  .peers-menu {
    position: relative;
  }
  .panel {
    position: absolute;
    right: 0;
    top: calc(100% + 0.25rem);
    z-index: 10;
    display: grid;
    gap: 0.6rem;
    width: min(30rem, calc(100vw - 2rem));
    padding: 0.75rem;
    border: 1px solid var(--border);
    border-radius: 6px;
    background: var(--surface);
  }
  ul {
    display: grid;
    gap: 0.6rem;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .line {
    display: flex;
    justify-content: space-between;
    gap: 0.75rem;
  }
  .address {
    font-family: ui-monospace, monospace;
    font-weight: 600;
  }
  li[data-state="connected"] .state {
    color: var(--accent);
  }
  li[data-state="dropped"] .state {
    color: var(--danger);
  }
  .char {
    display: grid;
    grid-template-columns: 8rem 1fr;
    column-gap: 0.5rem;
    margin-left: 1rem;
    font-size: 0.85rem;
  }
  .char .g {
    grid-column: 2;
    color: var(--muted);
  }
  .char[data-gate="notAllowed"],
  .char[data-gate="unverifiable"] {
    color: var(--danger);
    text-decoration: line-through;
  }
  .char[data-gate="grace"] .g {
    color: var(--eol-4h);
  }
  .aff {
    color: var(--muted);
  }
  .gate {
    font-size: 0.9rem;
  }
  p {
    margin: 0;
  }
  .muted {
    color: var(--muted);
  }
  .bad {
    color: var(--danger);
  }
  .trouble {
    border-color: var(--danger);
  }
  .actions {
    display: flex;
    justify-content: space-between;
  }
</style>
