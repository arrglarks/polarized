<script lang="ts">
  // The undo toast (ADR 0016 rules 12–14, 21, 23; spec #316 §1.8): offers to
  // undo this installation's latest undoable action in map `mapId`. It sits
  // in a corner of the map area, by the panel, and shows for 15 s, held
  // while the pointer is over it or focus is inside it. Rust keeps one undo
  // slot, so a newer action replaces the toast. It is announced through its
  // own live region and never takes focus. Cmd/Ctrl+Z presses Undo; Esc
  // inside it dismisses it. However it closes, Rust drops the record.
  //
  // Rust only notes a tidy up of the web (#688 D51). The picture from before
  // it is kept here while the toast shows, as what puts it back.
  import { onMount, tick, untrack } from "svelte";
  import { commands, events, type MapId, type Notice } from "./bindings";
  import { Countdown, POPUP_MS } from "./countdown.svelte";
  import { errorMessage } from "./errors";
  import { FocusFallback, canvas, nearestContainer, type Places } from "./focusFallback";
  import { markHandled, shortcutFires } from "./shortcuts";
  import TimeLeft from "./TimeLeft.svelte";
  import { isUndoShortcut, onMac, undoText } from "./undo";

  type Undoable = Extract<Notice, { kind: "Undoable" }>;

  let {
    mapId,
    showsWeb,
    takeTidyUp,
    onError,
  }: {
    mapId: MapId;
    showsWeb: boolean;
    /** What undoes the last tidy up on the page. It is given once. */
    takeTidyUp: () => (() => void) | null;
    onError: (message: string) => void;
  } = $props();

  let shown = $state.raw<Undoable | null>(null);
  /** What undoes the action on the page, once Rust has taken the undo. */
  let onPage: (() => void) | null = null;
  let toast = $state<HTMLElement>();
  const countdown = new Countdown();
  /** Where focus goes if the toast had it when it closed (rule 21). */
  let places: Places = {};
  const fallback = new FocusFallback();
  const mac = onMac();

  /** Shows `notice`'s toast, replacing any older one (one undo slot). */
  async function open(notice: Undoable) {
    // An older toast that had focus closes like any other (rule 21).
    if (toast) fallback.leaving(toast, places);
    places = acting();
    shown = notice;
    onPage = notice.action.kind === "TidiedUp" ? takeTidyUp() : null;
    countdown.start(dismiss);
    await tick();
    fallback.settle();
  }

  /**
   * The control whose action the toast offers to undo: the one focused as
   * the action's notice arrived, and its nearest container that takes
   * focus, else the canvas.
   */
  function acting(): Places {
    const active = document.activeElement;
    if (toast?.contains(active)) return places;
    if (!(active instanceof HTMLElement) || active === document.body) {
      return { openerContainer: canvas() };
    }
    const container = nearestContainer(active);
    return {
      opener: active,
      openerContainer: container.isConnected ? container : canvas(),
    };
  }

  async function close() {
    countdown.stop();
    if (toast) fallback.leaving(toast, places);
    shown = null;
    onPage = null;
    await tick();
    fallback.settle();
  }

  /** Closes the toast and runs `command` with the action it showed, `then`
   * what is left to do on the page. */
  async function closeWith(
    command: (mapId: MapId, token: number) => Promise<null>,
    then: (() => void) | null = null,
  ) {
    const action = shown;
    if (action === null) return;
    void close();
    try {
      await command(action.map_id, action.token);
      then?.();
    } catch (e) {
      onError(errorMessage(e));
    }
  }

  const undo = () => closeWith(commands.undo, onPage);
  const dismiss = () => closeWith(commands.forgetUndo);

  // The tree ends the offer to undo a tidy up, but no other (#688 D51).
  $effect(() => {
    if (!showsWeb && shown?.action.kind === "TidiedUp") untrack(() => void dismiss());
  });

  /** Cmd/Ctrl+Z anywhere the shortcut filter lets it through. */
  function windowKeydown(e: KeyboardEvent) {
    if (!shown || !isUndoShortcut(e, mac) || !shortcutFires(e)) return;
    markHandled(e);
    void undo();
  }

  function keydown(e: KeyboardEvent) {
    if (e.key !== "Escape") return;
    markHandled(e);
    void dismiss();
  }

  onMount(() => {
    let stop: (() => void) | undefined;
    let stopped = false;
    events.notice
      .listen(({ payload }) => {
        if (payload.kind === "Undoable" && payload.map_id === mapId) void open(payload);
      })
      .then((unlisten) => (stopped ? unlisten() : (stop = unlisten)));
    return () => {
      stopped = true;
      stop?.();
      countdown.stop();
    };
  });
</script>

<svelte:window onkeydown={windowKeydown} />

<!-- Present before any toast, so the message is announced when it changes. -->
<div class="visually-hidden" aria-live="polite">{shown ? undoText(shown.action) : ""}</div>

{#if shown}
  {#key shown.token}
    <!-- Esc inside it dismisses it, like × (rule 16). -->
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div
      class="toast"
      bind:this={toast}
      {@attach countdown.heldInside}
      onkeydown={keydown}
    >
      <span>{undoText(shown.action)}</span>
      <button onclick={undo}>Undo</button>
      <button class="icon" onclick={dismiss} aria-label="Dismiss">×</button>
      <TimeLeft ms={POPUP_MS} held={countdown.held} />
    </div>
  {/key}
{/if}

<style>
  /* MapView puts it in a corner of the map area, beside the panel. */
  .toast {
    position: relative;
    display: flex;
    align-items: center;
    gap: 0.6rem;
    padding: 0.55rem 0.6rem 0.55rem 0.9rem;
    border-radius: 8px;
    background: var(--text);
    color: var(--bg);
    box-shadow: 0 6px 20px rgb(0 0 0 / 0.25);
    overflow: hidden;
    max-width: 100%;
  }

  .toast button {
    background: transparent;
    color: inherit;
    border-color: color-mix(in srgb, var(--bg) 40%, transparent);
  }

  .toast button.icon {
    border-color: transparent;
  }

  span {
    flex: 1;
  }

  /* In a map area narrow for its text, the buttons go under what it says. */
  @container (max-width: 22rem) {
    .toast {
      flex-wrap: wrap;
      justify-content: flex-end;
    }

    span {
      flex-basis: 100%;
      overflow-wrap: anywhere;
    }
  }

  .visually-hidden {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
    white-space: nowrap;
  }
</style>
