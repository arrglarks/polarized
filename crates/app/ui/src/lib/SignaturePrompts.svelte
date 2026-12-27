<script lang="ts">
  // The signature prompts this installation shows (spec #100 §4.3, §6.5):
  // which signature is the hole of a connection end with no sig claimed.
  // They sit in the map area's stack of notifications, furthest from its
  // corner, and block nothing.
  // Choosing a candidate claims it onto that end; × dismisses the prompt and
  // claims nothing. Rust drops a prompt once its end is claimed.
  //
  // Once a prompt goes, focus that was in it moves to the next prompt, the
  // previous one, or else the canvas (rule 21).
  import { commands, type MapId, type SignaturePrompt } from "./bindings";
  import { canvas, FocusFallback } from "./focusFallback";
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

  const fallback = new FocusFallback();

  // Rust's push removes the prompt; by now the DOM shows it gone.
  $effect(() => {
    void prompts;
    fallback.settle();
  });

  /**
   * Plans where focus goes if the prompt that `control` sits in leaves:
   * the same control in the next prompt or the previous one, or else the
   * canvas.
   */
  function leaving(control: HTMLElement, selector: string) {
    const prompt = control.closest("section");
    if (!prompt) return;
    const same = (section: Element | null) =>
      section?.querySelector<HTMLElement>(selector) ?? null;
    fallback.leaving(prompt, {
      next: same(prompt.nextElementSibling),
      previous: same(prompt.previousElementSibling),
      openerContainer: canvas(),
    });
  }

  async function act(event: Event, selector: string, command: () => Promise<unknown>) {
    leaving(event.currentTarget as HTMLElement, selector);
    try {
      await command();
    } catch (e) {
      fallback.cancel();
      onError(e);
    }
  }

  function choose(event: Event, prompt: SignaturePrompt, sigId: string) {
    return act(event, ".option", () =>
      commands.claimSignature(mapId, prompt.connection, prompt.system_id, sigId),
    );
  }

  function dismiss(event: Event, prompt: SignaturePrompt) {
    return act(event, ".dismiss", () =>
      commands.dismissSignaturePrompt(mapId, prompt.connection, prompt.system_id),
    );
  }
</script>

{#if prompts.length > 0}
  <div class="prompts">
    {#each prompts as prompt (promptKey(prompt))}
      {@const question = `prompt-${promptKey(prompt)}`}
      <section class="prompt" role="status" aria-live="polite">
        <div class="head">
          <strong id={question}>{promptQuestion(prompt)}</strong>
          <button class="icon dismiss" onclick={(e) => dismiss(e, prompt)} aria-label="Dismiss"
            >×</button
          >
        </div>
        <span class="where">In {nameOf(prompt.system_id)}. Pick one to claim it.</span>
        <div class="options" role="listbox" aria-labelledby={question}>
          {#each prompt.candidates as sigId (sigId)}
            <button
              class="option"
              role="option"
              aria-selected="false"
              onclick={(e) => choose(e, prompt, sigId)}>{sigId}</button
            >
          {/each}
        </div>
      </section>
    {/each}
  </div>
{/if}

<style>
  /* MapView puts it in the map area's stack, past the notices. */
  .prompts {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: 0.5rem;
    max-width: min(22rem, 100%);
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
    min-width: 0;
    overflow-wrap: break-word;
  }

  .where {
    color: var(--muted);
    font-size: 0.8rem;
  }

  .option {
    font-family: monospace;
  }

  /* In a map area narrow for its text, all the room is for what it says. */
  @container (max-width: 14rem) {
    .prompt {
      padding-inline: 0.25rem;
    }

    .head {
      gap: 0.1rem;
    }
  }
</style>
