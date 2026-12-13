<script lang="ts">
  // PROTOTYPE (#181) A: today's join dialog; a gated invite unfolds its
  // policy, the warning and which of your characters pass.
  import CharCheck from "../CharCheck.svelte";
  import Dialog from "../Dialog.svelte";
  import PolicyList from "../PolicyList.svelte";
  import { ANONYMITY_WARNING, inviteKind, JOIN_POLICY, joinMap, proto, say, MAP_JOINED } from "../state.svelte";

  let { onClose }: { onClose: () => void } = $props();
  let invite = $state("");
  let resolving = $state(false);
  const kind = $derived(inviteKind(invite));

  $effect(() => {
    if (kind === "gated") {
      resolving = true;
      const t = setTimeout(() => (resolving = false), 700);
      return () => clearTimeout(t);
    }
  });

  function submit(e: Event) {
    e.preventDefault();
    if (!kind) return;
    joinMap(invite);
    if (kind === "gated") say(MAP_JOINED, "Switch on a character for Rift Night Ops in Characters: the map can't arrive until one passes.", "warn");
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
    {#if kind === "gated"}
      <section class="gated">
        <b>Rift Night Ops is gated.</b> Only characters in these can join:
        <PolicyList policy={JOIN_POLICY} {resolving} />
        <p class="warning">{ANONYMITY_WARNING}</p>
        <p class="help">Your characters:</p>
        <ul>
          {#each proto.chars as c (c.id)}
            <li><b>{c.name}</b> <CharCheck {c} policy={JOIN_POLICY} /></li>
          {/each}
        </ul>
      </section>
    {/if}
    <div class="actions">
      <button type="button" onclick={onClose}>Cancel</button>
      <button type="submit" class="primary" disabled={!kind}>Join</button>
    </div>
  </form>
</Dialog>

<style>
  .gated {
    margin-top: 0.75rem;
    padding-top: 0.75rem;
    border-top: 1px solid var(--border);
  }
  ul {
    margin: 0.2rem 0 0;
    padding-left: 1rem;
    font-size: 0.9rem;
  }
</style>
