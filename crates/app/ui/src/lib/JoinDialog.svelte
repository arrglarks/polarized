<script lang="ts">
  import { commands, type InvitePreview } from "./bindings";
  import Dialog from "./Dialog.svelte";
  import type { Focusable } from "./focusFallback";
  import { ANONYMITY_WARNING, checkText, kindLabel, policyNameText } from "./gated";
  import { isSubmitChord } from "./keys";
  import { alreadyInText, canJoin } from "./sharing";
  import { markHandled } from "./shortcuts";

  /** How long after the last keystroke a pasted invite is previewed. */
  const PREVIEW_DELAY_MS = 300;

  let { opener, onClose }: { opener: Focusable | null; onClose: () => void } = $props();

  let invite = $state("");
  let preview = $state.raw<InvitePreview | null>(null);

  const gate = $derived(preview?.gate ?? null);
  const alreadyIn = $derived(preview?.already_in ?? false);

  // What the invite is for, once it reads as one. A gated map shows what it
  // allows and how your characters fare; joining is never blocked by it. An
  // invite to a map you're in only adds its addresses.
  $effect(() => {
    const text = invite;
    preview = null;
    if (!canJoin(text)) return;
    let stale = false;
    const timer = setTimeout(() => {
      commands
        .previewInvite(text)
        .then((p) => !stale && (preview = p))
        // Not (yet) an invite: Join says why.
        .catch(() => {});
    }, PREVIEW_DELAY_MS);
    return () => {
      stale = true;
      clearTimeout(timer);
    };
  });

  /** Enter adds a line to the invite; Cmd/Ctrl+Enter joins (ADR 0016 rule 19). */
  function keydown(event: KeyboardEvent & { currentTarget: HTMLTextAreaElement }) {
    if (!isSubmitChord(event)) return;
    markHandled(event);
    event.currentTarget.form?.requestSubmit();
  }
</script>

<Dialog
  title="Join a map"
  verb={alreadyIn ? "Add addresses" : "Join"}
  busyVerb={alreadyIn ? "Adding…" : "Joining…"}
  canSubmit={canJoin(invite)}
  submit={() => commands.joinMap(invite)}
  {opener}
  {onClose}
>
  {#snippet children({ failed, errorId })}
    <label>
      Invite
      <!-- svelte-ignore a11y_autofocus -->
      <textarea
        bind:value={invite}
        onkeydown={keydown}
        autofocus
        rows="4"
        spellcheck="false"
        placeholder="polarized:…"
        aria-invalid={failed}
        aria-describedby={failed ? `join-help ${errorId}` : "join-help"}
      ></textarea>
    </label>
    <p id="join-help" class:already-in={alreadyIn}>
      {#if preview && alreadyIn}
        {alreadyInText(preview.name)} Cmd/Ctrl+Enter adds them.
      {:else}
        Paste the invite a member of the map sent you. The map arrives with the
        first sync with a member who is online. Cmd/Ctrl+Enter joins.
      {/if}
    </p>
    {#if preview && gate}
      <section class="gated" aria-label="Who can join">
        <p class="lead">
          <b>{preview.name} is gated.</b> Only characters in these can join:
        </p>
        <ul class="policy">
          {#each gate.policy as entry (`${entry.kind}:${entry.id}`)}
            <li><span class="kind">{kindLabel(entry.kind)}</span> {policyNameText(entry)}</li>
          {/each}
        </ul>
        {#if gate.names_unreachable}
          <p>Can't reach the EVE servers for the names, so only their IDs are shown.</p>
        {/if}
        <p class="warning">{ANONYMITY_WARNING}</p>
        {#if gate.characters.length > 0}
          <p>Your characters:</p>
          <ul class="characters">
            {#each gate.characters as c (c.character_id)}
              {@const check = checkText(c)}
              <li>
                <b>{c.name}</b>
                <span class="check" data-verdict={c.verdict}>{check.mark}</span>
                <span class="affiliation">{check.text}</span>
              </li>
            {/each}
          </ul>
        {/if}
      </section>
    {/if}
  {/snippet}
</Dialog>

<style>
  label {
    display: grid;
    gap: 0.3rem;
  }

  textarea {
    font: inherit;
    font-family: ui-monospace, monospace;
    font-size: 0.85rem;
    color: inherit;
    padding: 0.4rem 0.5rem;
    border: 1px solid var(--border);
    border-radius: 6px;
    background: var(--bg);
    resize: vertical;
    word-break: break-all;
  }

  p {
    margin: 0.4rem 0 0;
    color: var(--muted);
    font-size: 0.85rem;
  }

  .gated {
    margin-top: 0.75rem;
    padding-top: 0.75rem;
    border-top: 1px solid var(--border);
  }

  .gated .lead,
  .gated .warning,
  .already-in {
    color: var(--text);
  }

  ul {
    display: grid;
    gap: 0.15rem;
    margin: 0.3rem 0 0;
    padding: 0;
    list-style: none;
    font-size: 0.9rem;
  }

  .kind {
    display: inline-block;
    min-width: 4.5rem;
    font-size: 0.7rem;
    text-transform: uppercase;
    color: var(--muted);
  }

  .check[data-verdict="Passes"] {
    color: var(--accent);
  }

  .check[data-verdict="NotAllowed"],
  .check[data-verdict="Unverifiable"] {
    color: var(--danger);
  }

  .affiliation {
    color: var(--muted);
    font-size: 0.85rem;
  }
</style>
