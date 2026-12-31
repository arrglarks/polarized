<!--
  The removal question (spec #316 §13; rules 10b, 15, 16, 21, 29),
  attached to the control that started the removal:

    <RemovalQuestion trigger={{ kind: "Signature", system, sig_id }}>
      {#snippet control()}<button class="danger" onclick={…}>Remove…</button>{/snippet}
    </RemovalQuestion>

  The control runs its own command. When Rust's preview for `trigger`
  arrives, the question replaces the control: Rust's preview as its
  second line, Cancel, and one danger verb. When a peer's change, or
  another control's removal, takes the preview away, the question closes
  as a Cancel.
  Afterwards focus goes to the control, or else `fallback`, the panel,
  the card, the canvas.
-->
<script lang="ts">
  import { onDestroy, untrack, type Snippet } from "svelte";
  import { commands, type RemovalPreview, type RemovalTrigger } from "./bindings";
  import FollowUpQuestion from "./FollowUpQuestion.svelte";
  import { FollowUp } from "./followUp.svelte";
  import { canvas, firstOf, FocusFallback, focusOnceShown, type Focusable } from "./focusFallback";
  import { removalHost, removalQuestion, RemovalWatch, sameTrigger } from "./removal";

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

  /** Captured when the question opens. */
  let starterFallback: Focusable | null | undefined = null;
  let ownPanel: HTMLElement | null = null;
  const places = firstOf(
    () => starterFallback,
    () => ownPanel,
    () => host.panel(),
    () => host.card(),
    canvas,
  );
  // Chosen a frame later: a removal that closes the Connection panel
  // brings the System panel back only after the push that took it.
  const rest = new FocusFallback();
  const after: Focusable = {
    get isConnected() {
      return places.isConnected;
    },
    focus: () => focusOnceShown(() => places),
  };

  $effect(() => {
    if (preview) shown = preview;
    const step = untrack(() => watch.seen(preview !== null, question));
    if (step === "ask") untrack(open);
    else if (step === "cancel") question.dispose();
  });

  // The push that takes the preview away may take the control too (the
  // Connection panel of a removed connection): the confirm waits no more.
  onDestroy(() => watch.seen(false, question));

  function open() {
    starterFallback = fallback?.();
    ownPanel = place?.closest("aside")?.querySelector<HTMLElement>("h2[tabindex]") ?? null;
    follow?.open();
    onOpen?.();
  }

  async function confirm() {
    // The control comes back when the question closes, but the removal
    // may take it a moment later (its panel closes after the push): focus
    // then goes on down the fallback places.
    if (place) rest.leaving(place, { opener: after });
    try {
      await commands.confirmRemoval(host.mapId, "Remove");
    } catch (e) {
      rest.cancel();
      throw e;
    }
    // The question closes in the push that takes the preview away.
    await watch.gone();
    settleForAWhile();
  }

  /** Watches for the control leaving with focus, for a few frames. */
  function settleForAWhile(frames = 30) {
    rest.settle();
    if (frames > 1) requestAnimationFrame(() => settleForAWhile(frames - 1));
    else rest.cancel();
  }

  /** Cancel, Esc, or the question went with its control, or the control now
   * removes something else: Rust drops the preview asked about, unless it is
   * already another's or gone. */
  function cancelled() {
    if (shown && sameTrigger(shown.trigger, host.removal?.trigger)) commands.cancelRemoval(host.mapId).catch(host.onError);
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
    onConfirm={confirm}
    {onAnswered}
    onCancelled={cancelled}
    fallback={after}
  >
    {#snippet control()}{@render starter()}{/snippet}
  </FollowUpQuestion>
</div>

<style>
  .removal {
    display: contents;
  }
</style>
