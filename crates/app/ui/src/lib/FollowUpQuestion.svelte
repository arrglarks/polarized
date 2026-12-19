<!--
  The follow-up question (spec #316 §1.7; rules 15, 19, 21, 26). It draws
  its control until the control is clicked, then itself in the control's
  place until it is answered:

    <FollowUpQuestion message="Leave Ops?" detail="You'll need a new invite to rejoin."
      verb="Leave map" busyVerb="Leaving…" danger
      onConfirm={() => commands.leaveMap(id)} onAnswered={close} fallback={toggle}>
      {#snippet control(ask)}<button class="danger" onclick={ask}>Leave map…</button>{/snippet}
    </FollowUpQuestion>

  Cancel takes focus when it opens; there is no default button. Esc cancels
  it. Afterwards focus goes to the control once it is back, or else to
  `fallback` (rule 21). A question answered by picking one of several
  list options (Leads to's "Which hole?") draws them with `answers` in
  place of the verb: each option calls `answer` with what it runs, and
  only Cancel stays. Inside a closing surface (a menu), closing the
  surface cancels it. A question the app asks itself, after a command,
  opens through the exported `open()` (bind:this); an owner that must
  read or close it (the cascade removal question, opened when Rust's
  preview arrives) passes its own `question`. Logic lives in
  `followUp.svelte.ts`.
-->
<script lang="ts">
  import { onDestroy, tick, untrack, type Snippet } from "svelte";
  import { closingSurface } from "./closingSurface";
  import { FocusFallback, type Focusable } from "./focusFallback";
  import { FollowUp } from "./followUp.svelte";

  let {
    message,
    detail,
    verb,
    busyVerb,
    danger = false,
    canConfirm = true,
    onConfirm,
    onAnswered,
    onCancelled,
    fallback,
    question: given,
    control,
    chips,
    answers,
  }: {
    /** Bold, ending in a question that uses the verb: "Leave Ops?" */
    message: string;
    /** The muted second line: the cost, or a preview. */
    detail?: string;
    /** The verb's label; none with `answers`. */
    verb?: string;
    /** The verb's label while it runs: "Leaving…" */
    busyVerb?: string;
    /** Only for a destructive action (rule 26). */
    danger?: boolean;
    /** False while the chips have no choice the verb can act on. */
    canConfirm?: boolean;
    /** Runs the verb; a rejection keeps the question open with why. None
     * with `answers`. */
    onConfirm?: () => Promise<unknown>;
    /** After the verb succeeded and the question closed. */
    onAnswered?: () => void;
    /** After it closed unanswered, however that happened. */
    onCancelled?: () => void;
    /** Its state, if the owner needs to read or close it. */
    question?: FollowUp;
    /** Where focus goes if the control doesn't come back. */
    fallback?: Focusable | null;
    /** The control that starts it; call `ask` to open the question. */
    control: Snippet<[ask: () => void]>;
    /** Chips between the message and the buttons, if any. */
    chips?: Snippet;
    /** List options that each answer it, in place of the verb: an option
     * calls `answer` with what it runs, as the verb runs `onConfirm`. */
    answers?: Snippet<[answer: (run: () => Promise<unknown>) => void]>;
  } = $props();

  const question = untrack(() => given) ?? new FollowUp();
  const focus = new FocusFallback();
  const id = $props.id();
  let slot = $state<HTMLDivElement>();
  let box = $state<HTMLDivElement>();
  let cancelButton = $state<HTMLButtonElement>();

  /** The control, once it is back in its place. */
  const controlPlace: Focusable = {
    get isConnected() {
      return !question.asking && !!slot?.isConnected && focusable() !== null;
    },
    focus: (options) => focusable()?.focus(options),
  };

  function focusable(): HTMLElement | null {
    return slot?.querySelector<HTMLElement>("button, input, select, a[href], [tabindex]") ?? null;
  }

  /** Focus goes back to the control, or else to the fallback. */
  function leaving() {
    if (box) focus.leaving(box, { opener: controlPlace, openerContainer: fallback });
  }

  question.onCancel = () => {
    leaving();
    void tick().then(() => focus.settle());
    onCancelled?.();
  };

  const surface = closingSurface();
  $effect(() => surface?.onClose?.(question.dispose));
  onDestroy(question.dispose);

  async function ask() {
    question.ask();
    await tick();
    cancelButton?.focus();
  }

  /**
   * Opens the question without its control being clicked: for a question
   * the app asks after a command, as Rust's follow-ups to a map switch.
   */
  export function open() {
    void ask();
  }

  async function confirm(run: () => Promise<unknown>) {
    leaving();
    await question.answer(run);
    if (question.asking) {
      focus.cancel();
      return;
    }
    onAnswered?.();
    await tick();
    focus.settle();
  }
</script>

<div class="slot" bind:this={slot}>
  {#if question.asking}
    <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
    <div
      class="ask"
      role="group"
      aria-labelledby="{id}-message"
      aria-describedby={detail ? `${id}-detail` : undefined}
      bind:this={box}
      onkeydown={question.keydown}
    >
      <p class="message" id="{id}-message" aria-live="polite">{message}</p>
      {#if detail}
        <p class="detail" id="{id}-detail">{detail}</p>
      {/if}
      {@render chips?.()}
      {@render answers?.((run) => void confirm(run))}
      {#if question.failure}
        <p class="failure" role="alert">{question.failure}</p>
      {/if}
      <div class="buttons">
        <button
          type="button"
          bind:this={cancelButton}
          onclick={question.cancel}
          disabled={question.busy}>Cancel</button
        >
        {#if !answers && onConfirm}
          <button
            type="button"
            class:danger
            onclick={() => confirm(onConfirm)}
            disabled={!canConfirm}
            aria-disabled={question.busy}
          >
            {question.busy && busyVerb ? busyVerb : verb}
          </button>
        {/if}
      </div>
    </div>
  {:else}
    {@render control(ask)}
  {/if}
</div>

<style>
  .slot {
    display: contents;
  }

  .ask {
    /* In a row of buttons, it takes the row's whole width. */
    flex: 1 1 100%;
    display: grid;
    gap: 0.4rem;
    padding: 0.5rem 0.6rem;
    border: 1px dashed var(--danger);
    border-radius: 8px;
    background: var(--surface);
    font-size: 0.88rem;
  }

  p {
    margin: 0;
  }

  .message {
    font-weight: 600;
  }

  .detail {
    color: var(--muted);
  }

  .failure {
    color: var(--danger);
  }

  .buttons {
    display: flex;
    flex-wrap: wrap;
    justify-content: flex-end;
    gap: 0.5rem;
  }
</style>
