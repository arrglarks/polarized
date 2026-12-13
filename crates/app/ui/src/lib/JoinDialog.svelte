<script lang="ts">
  import { commands, type InvitePreview } from "./bindings";
  import { errorMessage } from "./errors";
  import { ANONYMITY_WARNING, checkText, kindLabel, policyNameText } from "./gated";
  import { canJoin } from "./sharing";

  /** How long after the last keystroke a pasted invite is previewed. */
  const PREVIEW_DELAY_MS = 300;

  let { onClose }: { onClose: () => void } = $props();

  let invite = $state("");
  let failure = $state<string | null>(null);
  let busy = $state(false);
  let preview = $state.raw<InvitePreview | null>(null);
  let dialog: HTMLDialogElement;

  const gate = $derived(preview?.gate ?? null);

  $effect(() => {
    dialog.showModal();
  });

  // What the invite is for, once it reads as one. A gated map shows what it
  // allows and how your characters fare; joining is never blocked by it.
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

  async function submit(event: SubmitEvent) {
    event.preventDefault();
    if (!canJoin(invite) || busy) return;
    busy = true;
    failure = null;
    try {
      await commands.joinMap(invite);
      onClose();
    } catch (e) {
      failure = errorMessage(e);
    } finally {
      busy = false;
    }
  }
</script>

<dialog bind:this={dialog} onclose={onClose} aria-labelledby="join-title" class="join-dialog">
  <form onsubmit={submit}>
    <h2 id="join-title">Join a map</h2>
    <label>
      Invite
      <!-- svelte-ignore a11y_autofocus -->
      <textarea
        bind:value={invite}
        autofocus
        rows="4"
        spellcheck="false"
        placeholder="polarized:…"
        aria-invalid={failure !== null}
        aria-describedby="join-help"
      ></textarea>
    </label>
    <p id="join-help">
      Paste the invite a member of the map sent you. The map arrives with the
      first sync with a member who is online.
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
    {#if failure}
      <p class="error" role="alert">{failure}</p>
    {/if}
    <div class="actions">
      <button type="button" onclick={() => dialog.close()}>Cancel</button>
      <button type="submit" class="primary" disabled={busy || !canJoin(invite)}>
        {busy ? "Joining…" : "Join"}
      </button>
    </div>
  </form>
</dialog>

<style>
  dialog {
    border: 1px solid var(--border);
    border-radius: 10px;
    background: var(--surface);
    color: var(--text);
    padding: 1.25rem;
    width: min(30rem, calc(100vw - 2rem));
  }

  dialog::backdrop {
    background: rgb(0 0 0 / 0.4);
  }

  h2 {
    margin: 0 0 1rem;
    font-size: 1.15rem;
  }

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

  .error {
    color: var(--danger);
  }

  .gated {
    margin-top: 0.75rem;
    padding-top: 0.75rem;
    border-top: 1px solid var(--border);
  }

  .gated .lead,
  .gated .warning {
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

  .actions {
    display: flex;
    justify-content: flex-end;
    gap: 0.5rem;
    margin-top: 1.25rem;
  }
</style>
