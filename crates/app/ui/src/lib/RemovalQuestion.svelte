<!--
  The cascade removal question (spec #316 §13; rules 10b, 15, 16, 21, 29),
  attached to the control that started the removal:

    <RemovalQuestion trigger={{ kind: "Signature", system, sig_id }}>
      {#snippet control()}<button class="danger" onclick={…}>Remove…</button>{/snippet}
    </RemovalQuestion>

  The control runs its own command. When Rust's preview for `trigger`
  arrives, the question replaces the control: Rust's preview as its
  second line, chips for the alternatives (Keep ‹A› / Keep ‹B›, or the
  paste offer's two), Cancel, and one danger verb that confirms the chosen
  alternative in one call. A chip previews its alternative; hover and
  focus preview nothing. When a peer's change, or another control's
  removal, takes the preview away, the question closes as a Cancel.
  Afterwards focus goes to the control, or else `fallback`, the panel,
  the card, the canvas.
-->
<script lang="ts">
  import { untrack, type Snippet } from "svelte";
  import { commands, type RemovalChoice, type RemovalPreview, type RemovalTrigger } from "./bindings";
  import FollowUpQuestion from "./FollowUpQuestion.svelte";
  import { FollowUp } from "./followUp.svelte";
  import { canvas, firstOf, type Focusable } from "./focusFallback";
  import { chosenAlternative, removalQuestion, sameChoice, sameTrigger } from "./removal";
  import { removalHost } from "./removalHost";
  import { RemovalWatch } from "./removalWatch";

  let {
    trigger,
    fallback,
    onOpen,
    onAnswered,
    control: starter,
  }: {
    /** The control this is, as Rust's preview names it. */
    trigger: RemovalTrigger;
    /** Where focus goes, before the panel, if the control doesn't come
     * back; read when the question opens. */
    fallback?: () => Focusable | null | undefined;
    /** The question has opened in the control's place. */
    onOpen?: () => void;
    /** The removal was confirmed and the question closed. */
    onAnswered?: () => void;
    /** The control that starts the removal. */
    control: Snippet;
  } = $props();

  const host = removalHost();
  const question = new FollowUp();
  const watch = new RemovalWatch();
  let follow = $state<ReturnType<typeof FollowUpQuestion>>();
  let place = $state<HTMLElement>();

  /** Rust's preview, while it is this control's. */
  const preview = $derived(sameTrigger(trigger, host.removal?.trigger) ? host.removal : null);
  /** The last preview of this control's, kept while the verb runs. */
  let shown = $state<RemovalPreview | null>(null);
  const text = $derived(shown && removalQuestion(shown, host.nameOf, host.characters));
  /** The chip picked here, until the preview follows it. */
  let picked = $state<RemovalChoice | null>(null);
  const chosen = $derived(text && chosenAlternative(text, picked));

  /** Captured when the question opens. */
  let starterFallback: Focusable | null | undefined = null;
  let ownPanel: HTMLElement | null = null;
  const after = firstOf(
    () => starterFallback,
    () => ownPanel,
    () => host.panel(),
    () => host.card(),
    canvas,
  );

  $effect(() => {
    if (preview) shown = preview;
    const step = untrack(() => watch.seen(preview !== null, question));
    if (step === "ask") untrack(open);
    else if (step === "cancel") question.dispose();
  });

  function open() {
    picked = null;
    starterFallback = fallback?.();
    ownPanel = place?.closest("aside")?.querySelector<HTMLElement>("h2[tabindex]") ?? null;
    void follow?.ask();
    onOpen?.();
  }

  function pick(choice: RemovalChoice) {
    const p = shown;
    if (!p || sameChoice(choice, chosen)) return;
    picked = choice;
    const previewing =
      typeof choice === "object" && choice.Keep !== undefined
        ? commands.previewConnectionRemoval(host.mapId, p.connection, choice.Keep)
        : typeof choice === "object" && choice.Paste !== undefined && p.paste
          ? commands.previewMissingRemoval(host.mapId, p.from, p.paste.missing, choice.Paste)
          : null;
    previewing?.catch(host.onError);
  }

  async function confirm() {
    if (chosen === null) return;
    await commands.confirmRemoval(host.mapId, chosen);
    // The question closes in the push that takes the preview away, so
    // focus settles on the page as the removal left it.
    await watch.gone();
  }

  /** Cancel, Esc, or the question went with its control: Rust drops the
   * preview, unless it is already another's or gone. */
  function cancelled() {
    picked = null;
    if (preview) commands.cancelRemoval(host.mapId).catch(host.onError);
  }
</script>

<div class="removal" bind:this={place}>
  <FollowUpQuestion
    bind:this={follow}
    {question}
    message={text?.message ?? ""}
    detail={text?.detail}
    verb={text?.verb ?? "Remove"}
    busyVerb={text?.busyVerb}
    danger
    canConfirm={chosen !== null}
    onConfirm={confirm}
    {onAnswered}
    onCancelled={cancelled}
    fallback={after}
  >
    {#snippet control()}{@render starter()}{/snippet}
    {#snippet chips()}
      {#if text && text.chips.length > 0}
        <div class="chips" role="radiogroup" aria-label="What to remove">
          {#each text.chips as chip (chip.label)}
            <button
              type="button"
              class="chip"
              role="radio"
              aria-checked={sameChoice(chip.choice, chosen)}
              onclick={() => pick(chip.choice)}>{chip.label}</button
            >
          {/each}
        </div>
      {/if}
    {/snippet}
  </FollowUpQuestion>
</div>

<style>
  .removal {
    display: contents;
  }

  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: 0.3rem;
  }
</style>
