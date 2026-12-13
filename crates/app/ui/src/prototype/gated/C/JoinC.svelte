<script lang="ts">
  // PROTOTYPE (#181) C: join shows the invite as a card; choosing your
  // characters happens in the access hub, which opens after joining.
  import Dialog from "../Dialog.svelte";
  import PolicyList from "../PolicyList.svelte";
  import { ANONYMITY_WARNING, inviteKind, JOIN_POLICY, joinMap, proto } from "../state.svelte";

  let { onClose }: { onClose: () => void } = $props();
  let invite = $state("");
  const kind = $derived(inviteKind(invite));

  function submit(e: Event) {
    e.preventDefault();
    if (!kind) return;
    joinMap(invite);
    if (kind === "gated") proto.hub = true;
    onClose();
  }
</script>

<Dialog title="Join a map" {onClose}>
  <form onsubmit={submit}>
    <label class="field">
      Invite
      <!-- svelte-ignore a11y_autofocus -->
      <textarea bind:value={invite} autofocus rows="3" spellcheck="false" placeholder="polarized:…"></textarea>
    </label>
    <p class="help">Prototype: paste anything. Text with “open” in it is an ungated invite.</p>
    {#if kind}
      <div class="card">
        <b>{kind === "gated" ? "Rift Night Ops" : "Open chain"}</b>
        {#if kind === "gated"}
          <p>🔒 Gated. Only characters in these can join:</p>
          <PolicyList policy={JOIN_POLICY} />
          <p class="warning">{ANONYMITY_WARNING}</p>
        {:else}
          <p class="help">Anyone with the invite can join.</p>
        {/if}
      </div>
    {/if}
    <div class="actions">
      <button type="button" onclick={onClose}>Cancel</button>
      <button type="submit" class="primary" disabled={!kind}>{kind === "gated" ? "Join and choose characters" : "Join"}</button>
    </div>
  </form>
</Dialog>

<style>
  .card {
    margin-top: 0.75rem;
    padding: 0.75rem;
    border: 1px dashed var(--border);
    border-radius: 8px;
    background: var(--bg);
  }
  .card p {
    margin: 0.4rem 0 0;
  }
</style>
