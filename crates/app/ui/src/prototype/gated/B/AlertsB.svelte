<script lang="ts">
  // PROTOTYPE (#181) B: a banner over the map while something about the
  // gate is wrong, and a blocking alert when you lose the map.
  import Dialog from "../Dialog.svelte";
  import {
    activeMap,
    graceLeftText,
    isOn,
    passes,
    onChars,
    proto,
    refusalText,
  } from "../state.svelte";

  const m = $derived(activeMap());
  const graceFrom = $derived(
    proto.esiDown !== null && m.policy
      ? Math.min(...onChars(m.id).map((c) => c.checkedAt ?? Date.now()))
      : null,
  );

  function chooseCharacter() {
    proto.alert = null;
    const off = proto.chars.filter((c) => !isOn(c.id, m.id));
    const pick = off.find((c) => passes(c.corp, m.policy!)) ?? off[0];
    if (pick) proto.gateFlow = { charId: pick.id, mapId: m.id };
  }
</script>

{#if m.policy}
  {#if m.dropped}
    <div class="banner bad" role="alert">
      <b>Disconnected from {m.name}.</b> None of your characters on it is in an allowed corp or alliance. You
      keep your copy, but get no new updates.
      <button onclick={chooseCharacter}>Switch on a character…</button>
    </div>
  {:else if m.refusal}
    <div class="banner bad" role="alert">{refusalText(m.refusal, m.name).long}</div>
  {:else if onChars(m.id).length === 0}
    <div class="banner warn">
      <b>{m.name} is gated:</b> switch on a character that passes before it can sync.
      <button onclick={chooseCharacter}>Choose a character…</button>
    </div>
  {:else if graceFrom !== null}
    <div class="banner warn" role="status">
      <b>EVE servers unreachable.</b> Members keep syncing on their last check; yours was
      {Math.round((Date.now() - graceFrom) / 3_600_000)} h ago, so you stay in for another {graceLeftText(graceFrom)}.
      Anyone never checked can't join until they're back.
    </div>
  {/if}
{/if}

{#if proto.alert}
  <Dialog title={proto.alert.title} onClose={() => (proto.alert = null)}>
    <p>{proto.alert.body}</p>
    <div class="actions">
      <button onclick={() => (proto.alert = null)}>Not now</button>
      {#if proto.alert.action}
        <button class="primary" onclick={chooseCharacter}>{proto.alert.action}</button>
      {/if}
    </div>
  </Dialog>
{/if}

<style>
  .banner {
    position: absolute;
    top: 3.4rem;
    left: 50%;
    transform: translateX(-50%);
    z-index: 5;
    width: min(46rem, calc(100% - 2rem));
    padding: 0.55rem 0.8rem;
    border: 1px solid var(--border);
    border-left: 5px solid var(--eol-4h);
    border-radius: 6px;
    background: var(--surface);
    box-shadow: 0 2px 10px rgb(0 0 0 / 0.12);
  }
  .banner.bad {
    border-left-color: var(--danger);
  }
  .banner button {
    margin-left: 0.5rem;
  }
</style>
