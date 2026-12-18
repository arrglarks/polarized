<!--
  The editable field (spec #316 §1.4): a single-line or multi-line field that
  edits in place. Enter (single-line) or Cmd/Ctrl+Enter (multi-line) or
  leaving it commits; Esc in a changed field puts the pushed value back.
  `editing` tells the surface while an edit is open, and a closing surface
  calls `commit()` first. Logic lives in `fieldEdit.svelte.ts`.
-->
<script lang="ts">
  import { untrack } from "svelte";
  import { closingSurface } from "./closingSurface";
  import { FieldEdit } from "./fieldEdit.svelte";

  let {
    label,
    value,
    onCommit,
    multiline = false,
    maxlength,
    placeholder,
    type = "text",
    labelHidden = false,
    unavailable = null,
    editing = $bindable(false),
  }: {
    label: string;
    /** Keeps the label for assistive technology only, where the field's
     * place says what it is (a signature row's name). */
    labelHidden?: boolean;
    /** The latest pushed value; `null` shows as empty. */
    value: string | null;
    /** Writes the field's value; a rejection keeps the field open with it. */
    onCommit: (value: string) => Promise<unknown>;
    multiline?: boolean;
    maxlength?: number;
    placeholder?: string;
    /** A single-line field's kind. A `datetime-local` field commits when you
     * leave the whole field, not when you move between its parts (which
     * stay inside the one input), and an open picker keeps its own keys
     * (rules 16, 19). */
    type?: "text" | "datetime-local";
    /** Why the field can't be edited for now: it is disabled, with this
     * reason in text under it (rule 32). */
    unavailable?: string | null;
    editing?: boolean;
  } = $props();

  // svelte-ignore state_referenced_locally
  const field = new FieldEdit(value ?? "", (v: string) => onCommit(v), { multiline });
  const id = $props.id();
  let wrapper = $state<HTMLDivElement>();
  let input = $state<HTMLInputElement | HTMLTextAreaElement>();

  // A push: untracked, so the field's own state doesn't re-run it.
  $effect.pre(() => {
    const pushed = value ?? "";
    untrack(() => field.pushed(pushed));
  });

  $effect(() => {
    editing = field.editing;
  });

  // A closing surface (a menu, a side panel) commits the field first, and
  // stays open with the error if that fails (rule 5).
  const surface = closingSurface();
  $effect(() => surface?.onClosing(() => (field.editing ? field.commit() : undefined)));

  const describedBy = $derived(
    [
      unavailable !== null && `${id}-why`,
      field.peerValue !== null && `${id}-peer`,
      field.failure !== null && `${id}-error`,
    ]
      .filter(Boolean)
      .join(" ") || undefined,
  );

  /** Commits the field now, as a closing surface does first (rule 5).
   * Whether it holds nothing uncommitted afterwards. */
  export function commit(): Promise<boolean> {
    return field.commit();
  }

  /** Puts `value` in place of what you typed and commits it once: a
   * possible-type chip clicked over typed text (rule 8). */
  export function replace(value: string): Promise<void> {
    return field.replace(value);
  }

  /** Leaving the field commits it, unless focus moves to its own Use theirs. */
  function focusout(event: FocusEvent) {
    const next = event.relatedTarget as Node | null;
    if (next && wrapper?.contains(next)) return;
    // The window lost focus (another app, another window): the field keeps
    // it, and you come back to your edit.
    if (document.activeElement === input) return;
    field.commit();
  }

  function useTheirs() {
    field.useTheirs();
    input?.focus();
  }
</script>

<div
  class="field"
  class:dirty={field.editing && field.failure === null}
  class:error={field.failure !== null}
  bind:this={wrapper}
  onfocusout={focusout}
>
  <label>
    <span class="label" class:visually-hidden={labelHidden}>{label}</span>
    {#if multiline}
      <textarea
        bind:this={input}
        bind:value={field.draft}
        aria-describedby={describedBy}
        disabled={unavailable !== null}
        rows="3"
        {placeholder}
        onkeydown={field.keydown}
      ></textarea>
    {:else}
      <input
        bind:this={input}
        {type}
        bind:value={field.draft}
        aria-describedby={describedBy}
        disabled={unavailable !== null}
        {maxlength}
        {placeholder}
        onkeydown={field.keydown}
      />
    {/if}
  </label>
  {#if unavailable !== null}
    <p class="why" id="{id}-why">{unavailable}</p>
  {/if}
  {#if field.peerValue !== null}
    <p class="peer" id="{id}-peer" role="status">
      A peer changed this to “{field.peerValue}”.
      <button
        type="button"
        class="link"
        onmousedown={(e) => e.preventDefault()}
        onclick={useTheirs}>Use theirs</button
      >
    </p>
  {/if}
  {#if field.failure !== null}
    <p class="failure" id="{id}-error" role="alert">{field.failure}</p>
  {/if}
</div>

<style>
  .field {
    display: grid;
    gap: 0.2rem;
  }

  label {
    display: contents;
  }

  /* Variant B of the prototype (#299): a quiet field that reads as text. */
  .label {
    color: var(--muted);
    font-size: 0.78rem;
    text-transform: uppercase;
    letter-spacing: 0.04em;
  }

  input,
  textarea {
    width: 100%;
    padding: 0.3rem 0.5rem;
    border: 1px solid transparent;
    border-radius: 6px;
    background: transparent;
    resize: vertical;
  }

  /* A placeholder stands for a value given elsewhere, such as an inferred
     hole type (#259): typing overrides it. */
  input::placeholder,
  textarea::placeholder {
    font-style: italic;
    color: var(--muted);
  }

  input:hover,
  textarea:hover {
    border-color: var(--border);
  }

  input:focus,
  textarea:focus {
    border-color: var(--accent);
    background: var(--bg);
  }

  .dirty input,
  .dirty textarea {
    border-color: var(--eol-4h);
  }

  .error input,
  .error textarea {
    border-color: var(--danger);
  }

  p {
    margin: 0;
    font-size: 0.8rem;
  }

  .why {
    color: var(--muted);
  }

  input:disabled:hover,
  textarea:disabled:hover {
    border-color: transparent;
  }

  .peer {
    color: var(--eol-4h);
  }

  .visually-hidden {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
    white-space: nowrap;
  }

  .failure {
    color: var(--danger);
  }
</style>
