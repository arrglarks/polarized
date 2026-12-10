<script lang="ts">
  // The signature prompts this installation shows (spec #100 §4.3, §6.5):
  // which signature is the hole of a connection end with no sig claimed.
  // They sit in a corner of the map and block nothing. Choosing a
  // candidate claims it onto that end; × dismisses the prompt and claims
  // nothing. Rust drops a prompt once its end is claimed.
  import { commands, type MapId, type SignaturePrompt } from "./bindings";
  import { promptKey, promptQuestion } from "./prompts";

  let {
    mapId,
    prompts,
    nameOf,
    onError,
  }: {
    mapId: MapId;
    prompts: SignaturePrompt[];
    nameOf: (systemId: number) => string;
    onError: (e: unknown) => void;
  } = $props();

  async function choose(prompt: SignaturePrompt, sigId: string) {
    try {
      await commands.claimSignature(mapId, prompt.connection, prompt.system_id, sigId);
    } catch (e) {
      onError(e);
    }
  }

  async function dismiss(prompt: SignaturePrompt) {
    try {
      await commands.dismissSignaturePrompt(mapId, prompt.connection, prompt.system_id);
    } catch (e) {
      onError(e);
    }
  }
</script>

{#if prompts.length > 0}
  <div class="prompts">
    {#each prompts as prompt (promptKey(prompt))}
      <section class="prompt" role="status" aria-live="polite">
        <div class="head">
          <strong>{promptQuestion(prompt)}</strong>
          <button class="close" onclick={() => dismiss(prompt)} aria-label="Dismiss">×</button>
        </div>
        <span class="where">In {nameOf(prompt.system_id)}</span>
        <div class="candidates">
          {#each prompt.candidates as sigId (sigId)}
            <button class="sig" onclick={() => choose(prompt, sigId)}>{sigId}</button>
          {/each}
        </div>
      </section>
    {/each}
  </div>
{/if}

<style>
  .prompts {
    position: absolute;
    right: 0.75rem;
    bottom: 0.75rem;
    z-index: 9;
    display: grid;
    gap: 0.5rem;
    max-width: min(22rem, calc(100% - 1.5rem));
  }

  .prompt {
    display: grid;
    gap: 0.35rem;
    padding: 0.5rem 0.75rem;
    border: 1px solid var(--border);
    border-left: 4px solid var(--accent);
    border-radius: 6px;
    background: var(--surface);
    box-shadow: 0 4px 16px rgb(0 0 0 / 0.15);
    font-size: 0.9rem;
  }

  .head {
    display: flex;
    align-items: start;
    gap: 0.5rem;
  }

  strong {
    flex: 1;
  }

  .where {
    color: var(--muted);
    font-size: 0.8rem;
  }

  .candidates {
    display: flex;
    flex-wrap: wrap;
    gap: 0.35rem;
  }

  .sig {
    font-family: monospace;
  }

  .close {
    border: none;
    padding: 0 0.25rem;
    background: none;
  }
</style>
