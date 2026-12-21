<!--
  The owner's controls in the Network menu (ADR 0018, #406): the fork
  notice for everyone; for the owner, keeping the previous owner on as a
  manager, each manager with Remove and Hand ownership over…, and the
  members it can make managers. Members are named by their characters on
  the roster. Rust decides who sees what (ADR 0008); each command names its
  map.
-->
<script lang="ts">
  import { commands, type MapId, type OwnershipControls } from "./bindings";
  import FollowUpQuestion from "./FollowUpQuestion.svelte";
  import { FROZEN_TEXT, roleMemberText } from "./ownership";

  let {
    mapId,
    controls,
    onError,
  }: {
    mapId: MapId;
    controls: OwnershipControls;
    onError: (e: unknown) => void;
  } = $props();

  let busy = $state(false);

  async function run(command: () => Promise<unknown>) {
    if (busy) return;
    busy = true;
    try {
      await command();
    } catch (e) {
      onError(e);
    } finally {
      busy = false;
    }
  }
</script>

{#if controls.frozen}
  <p class="trouble frozen" role="status">{FROZEN_TEXT}</p>
{/if}
{#if controls.is_owner}
  <section class="ownership" aria-label="Managers">
    {#if controls.previous_owner}
      {@const previous = controls.previous_owner}
      <div class="previous-owner" role="group" aria-label="Previous owner">
        <p>
          <b>{roleMemberText(previous)}</b> handed ownership to you. Make them a manager?
        </p>
        <div class="actions">
          <button aria-disabled={busy} onclick={() => run(() => commands.addManager(mapId, previous.key))}
            >Make manager</button
          >
          <button aria-disabled={busy} onclick={() => run(() => commands.declinePreviousOwner(mapId))}
            >No</button
          >
        </div>
      </div>
    {/if}
    <p><b>Managers</b> edit the ACL. You pick them.</p>
    {#if controls.managers.length === 0}
      <p class="muted">No managers yet.</p>
    {:else}
      <ul class="managers" aria-label="Managers">
        {#each controls.managers as manager (manager.key)}
          {@const name = roleMemberText(manager)}
          <li class="manager" data-key={manager.key}>
            <span class="name">{name}</span>
            <div class="actions">
              <button
                aria-label="Remove {name} as manager"
                aria-disabled={busy}
                onclick={() => run(() => commands.removeManager(mapId, manager.key))}>Remove</button
              >
              <FollowUpQuestion
                message="Hand ownership of this map to {name}?"
                detail="They pick the managers from then on. You can't take it back."
                verb="Hand over"
                busyVerb="Handing over…"
                danger
                onConfirm={() => commands.handOverOwnership(mapId, manager.key)}
              >
                {#snippet control(ask)}
                  <button aria-label="Hand ownership to {name}…" onclick={ask}>Hand over…</button>
                {/snippet}
              </FollowUpQuestion>
            </div>
          </li>
        {/each}
      </ul>
    {/if}
    {#if controls.candidates.length > 0}
      <ul class="candidates" aria-label="Members you can make managers">
        {#each controls.candidates as candidate (candidate.key)}
          {@const name = roleMemberText(candidate)}
          <li class="candidate" data-key={candidate.key}>
            <span class="name">{name}</span>
            <button
              aria-label="Make {name} a manager"
              aria-disabled={busy}
              onclick={() => run(() => commands.addManager(mapId, candidate.key))}>Make manager</button
            >
          </li>
        {/each}
      </ul>
    {/if}
  </section>
{/if}

<style>
  .ownership {
    display: grid;
    gap: 0.35rem;
    font-size: 0.9rem;
  }

  ul {
    display: grid;
    gap: 0.3rem;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  li {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 0.4rem;
  }

  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: 0.4rem;
  }

  .previous-owner {
    display: grid;
    gap: 0.3rem;
    padding: 0.4rem 0.5rem;
    border: 1px dashed var(--accent);
    border-radius: 8px;
  }

  p {
    margin: 0;
  }

  .muted {
    color: var(--muted);
  }

  .trouble {
    color: var(--danger);
  }
</style>
