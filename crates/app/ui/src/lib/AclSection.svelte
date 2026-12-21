<script lang="ts">
  // A gated map's owner, managers and ACL in the Network menu (ADR 0018):
  // shown to every member, and edited here by the owner and managers. Each
  // edit is one change; Rust signs it, sends it to every peer, and refuses
  // one that would lock this member out, with a reason shown here.
  //
  // Adding a character is an action with its argument (spec #316 §1.6): an
  // exact name, looked up on ESI, then confirmed with its corp, and a
  // warning when it isn't in the access policy.
  import { ActionArgument } from "./actionArgument.svelte";
  import ActionWithArgument from "./ActionWithArgument.svelte";
  import { aclCountText, aclStateText, addWarning, characterText, holderText, managersText } from "./acl";
  import { commands, type CharacterCheck, type MapId, type PeersAcl, type UiAclEdit } from "./bindings";
  import { checkText } from "./gated";

  let {
    mapId,
    acl,
    onError,
  }: {
    mapId: MapId;
    acl: PeersAcl;
    onError: (e: unknown) => void;
  } = $props();

  /** The character looked up, waiting to be confirmed. */
  let candidate = $state.raw<CharacterCheck | null>(null);
  /** Why the last edit was refused. */
  let refusal = $state<string | null>(null);
  let busy = $state(false);

  const full = $derived(acl.characters.length >= acl.max);
  const warning = $derived(candidate && addWarning(candidate));

  const lookup = new ActionArgument<string>({
    empty: "",
    isEmpty: (name) => name.trim() === "",
    action: async (name) => {
      candidate = null;
      candidate = await commands.resolveAclCharacter(mapId, name.trim());
    },
  });

  async function edit(change: UiAclEdit): Promise<boolean> {
    busy = true;
    try {
      const outcome = await commands.editAcl(mapId, change);
      refusal = outcome.kind === "Refused" ? outcome.reason : null;
      return outcome.kind === "Signed";
    } catch (e) {
      onError(e);
      return false;
    } finally {
      busy = false;
    }
  }

  async function confirmAdd() {
    if (!candidate) return;
    if (await edit({ kind: "Add", character_id: candidate.character_id })) candidate = null;
  }
</script>

<section class="acl" aria-label="ACL">
  <p class="owner" aria-label="Owner">
    <b>Owner:</b>
    {acl.owner ? holderText(acl.owner) : "nobody: ownership was handed to two members at once"}
  </p>
  <!-- The owner gets its managers in its own controls (OwnershipControls). -->
  {#if acl.managers}
    <p class="managers" aria-label="Managers"><b>Managers:</b> {managersText(acl.managers)}</p>
  {/if}
  <p class="acl-state" data-on={acl.on}><b>ACL:</b> {aclStateText(acl)}</p>
  {#if acl.characters.length > 0}
    <ul class="acl-characters" aria-label="Characters on the ACL">
      {#each acl.characters as c (c.character_id)}
        <li>
          <span class="name">{characterText(c)}</span>
          {#if acl.can_edit}
            <button
              type="button"
              class="icon"
              aria-label="Remove {characterText(c)}"
              disabled={busy}
              onclick={() => edit({ kind: "Remove", character_id: c.character_id })}>×</button
            >
          {/if}
        </li>
      {/each}
    </ul>
  {/if}
  <p class="muted count">{aclCountText(acl)}</p>

  {#if acl.can_edit}
    <div class="edit">
      <button type="button" disabled={busy} onclick={() => edit({ kind: "SetOn", on: !acl.on })}>
        {acl.on ? "Turn the ACL off" : "Turn the ACL on"}
      </button>
      <ActionWithArgument
        label="Add a character"
        verb="Look up"
        busyVerb="Looking up…"
        arg={lookup}
        disabled={full}
      >
        {#snippet control({ failed, errorId })}
          <input
            bind:value={lookup.value}
            onkeydown={(e) => lookup.keydown(e)}
            placeholder="Exact character name"
            aria-label="Exact character name"
            aria-invalid={failed}
            aria-describedby={failed ? errorId : undefined}
            disabled={full}
          />
        {/snippet}
      </ActionWithArgument>
      {#if candidate}
        {@const check = checkText(candidate)}
        <div class="confirm" role="group" aria-label="Add {candidate.name}?">
          <p><b>Add {candidate.name}?</b> <span class="muted">{check.mark} {check.text}</span></p>
          {#if warning}
            <p class="warning" role="note">{warning}</p>
          {/if}
          <div class="buttons">
            <button type="button" class="primary" disabled={busy || full} onclick={confirmAdd}>Add</button>
            <button type="button" disabled={busy} onclick={() => (candidate = null)}>Cancel</button>
          </div>
        </div>
      {/if}
      {#if refusal}
        <p class="trouble refusal" role="alert">{refusal}</p>
      {/if}
    </div>
  {/if}
</section>

<style>
  .acl {
    display: grid;
    gap: 0.25rem;
    font-size: 0.9rem;
  }

  p {
    margin: 0;
  }

  .acl-characters {
    display: flex;
    flex-wrap: wrap;
    gap: 0.3rem;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .acl-characters li {
    display: flex;
    align-items: center;
    gap: 0.3rem;
    padding: 0.1rem 0.2rem 0.1rem 0.5rem;
    border: 1px solid var(--border);
    border-radius: 999px;
    font-size: 0.85rem;
  }

  .acl-characters button {
    padding: 0 0.3rem;
    font-size: inherit;
  }

  .edit {
    display: grid;
    gap: 0.4rem;
    justify-items: start;
  }

  .confirm {
    display: grid;
    gap: 0.25rem;
  }

  .buttons {
    display: flex;
    gap: 0.4rem;
  }

  .warning {
    color: var(--eol-4h);
  }

  .muted {
    color: var(--muted);
  }

  .trouble {
    color: var(--danger);
  }
</style>
