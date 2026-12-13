<script lang="ts">
  // PROTOTYPE (#181) C: the gated map's access button in the header. Its
  // colour is how the gate stands; it opens the access hub.
  import { activeMap, onChars, proto } from "../state.svelte";

  const m = $derived(activeMap());
  const peers = $derived(proto.peers[m.id] ?? []);
  const level = $derived(
    m.dropped || m.refusal
      ? "bad"
      : onChars(m.id).length === 0 || proto.esiDown !== null || peers.some((p) => p.state === "dropped")
        ? "warn"
        : "ok",
  );
  const word = $derived(
    m.dropped ? "disconnected" : m.refusal ? "refused" : onChars(m.id).length === 0 ? "choose characters" : proto.esiDown !== null ? "EVE unreachable" : "",
  );
</script>

{#if m.policy}
  <button class="badge" data-level={level} aria-expanded={proto.hub} onclick={() => (proto.hub = !proto.hub)}>
    <span class="dot"></span>🔒 Access{#if word}: {word}{/if}
  </button>
{/if}

<style>
  .badge {
    display: flex;
    align-items: center;
    gap: 0.35rem;
  }
  .dot {
    width: 0.55rem;
    height: 0.55rem;
    border-radius: 50%;
    background: var(--accent);
  }
  [data-level="warn"] .dot {
    background: var(--eol-4h);
  }
  [data-level="bad"] {
    border-color: var(--danger);
    color: var(--danger);
  }
  [data-level="bad"] .dot {
    background: var(--danger);
    animation: pulse 1s infinite alternate;
  }
  @keyframes pulse {
    to {
      opacity: 0.3;
    }
  }
</style>
